//! Sessão de viagem: junta as peças puras de `trip`, `route_progress` e
//! `trip_track` num acompanhamento que recebe uma leitura do GPS por vez e
//! devolve o que a tela mostra (próxima parada, quanto falta, chegada, desvio).
//! A ordem das paradas não muda aqui: vem do plano, e um recálculo por desvio
//! trava as pendentes na ordem em que estão.

use serde::{Deserialize, Serialize};

use crate::coords::LatLng;
use crate::geo::haversine_meters;
use crate::plan::Place;
use crate::route_progress::{
    angle_delta, bearing_deg, distance_m, lerp_angle, project_on_line_in, projection_at, remaining_fraction,
    remaining_line, LngLat, Projection,
};
use crate::trip::{
    has_arrived, has_passed, is_off_route, log_fix, log_go, log_stop, new_trip_log, should_reroute,
    snap_radius, summarize_trip, Fix, RouteChange, TripBaseline, TripLog, TripStatus, TripSummary,
};
use crate::trip_track::{
    new_track, track_arrive, track_fix, track_leave, track_pause, track_reroute, track_resume, TripTrack,
};

/// Depois de chegar, a viagem só pergunta "Seguindo para a próxima parada?" quando o carro
/// se afasta tanto da parada (manobrar e estacionar não conta). Cada "Ainda não" soma mais isto.
pub const LEAVE_PROMPT_M: f64 = 1_000.0;
/// Leituras mais espaçadas que isto não dão uma velocidade confiável.
const MAX_SPEED_GAP_MS: i64 = 60_000;
/// Leitura com incerteza maior que isto é ignorada (o GPS "pula" em ruas estreitas e túneis)...
const MAX_ACCURACY_M: f64 = 60.0;
/// ...mas depois de tantas seguidas se aceita mesmo assim, para não ficar cego.
const MAX_REJECTED_FIXES: u32 = 4;
/// Salto impossível entre duas leituras: acima desta velocidade (m/s) e de `JUMP_MIN_M`.
const MAX_SPEED_MS: f64 = 60.0;
const JUMP_MIN_M: f64 = 120.0;
/// Folga para trás ao procurar o carro na linha, e margem à frente (m); soma-se o que o carro anda.
const PROGRESS_BACK_M: f64 = 15.0;
const PROGRESS_AHEAD_M: f64 = 250.0;
/// Saiu da rota só se ficar fora por este tempo seguido (ms), além das leituras seguidas.
const OFF_ROUTE_MIN_MS: i64 = 3_000;
const OFF_ROUTE_MIN_FIXES: u32 = 3;
/// Quando o carro em movimento diverge mais que este ângulo (graus) da via prevista, não força a
/// seta para a curva que ele não fez e detecta a saída da rota mais cedo.
const DIVERGE_ANGLE_DEG: f64 = 45.0;
const DIVERGE_UNSNAP_M: f64 = 18.0;
const DIVERGE_OFF_M: f64 = 28.0;
/// Direção: só confia no deslocamento acima disto (m) e com o carro andando acima de MOVING_MS (m/s).
const HEADING_MIN_MOVE_M: f64 = 12.0;
const MOVING_MS: f64 = 1.5;
/// Quanto a direção nova pesa sobre a anterior (suaviza os giros do GPS).
const HEADING_BLEND: f64 = 0.5;
/// Fora da via, mudanças de direção menores que isto (graus) são ruído do GPS/bússola e são ignoradas.
const HEADING_DEADBAND_DEG: f64 = 10.0;
/// Tempo previsto passa a valer o ritmo real do carro depois de andar isto (m) com o carro em movimento.
const PACE_MIN_M: f64 = 400.0;
const PACE_MIN_S: f64 = 40.0;
const PACE_HALF_M: f64 = 3_000.0;
const PACE_MAX_WEIGHT: f64 = 0.7;

fn ll(place: &Place) -> LatLng {
    LatLng::new(place.lat, place.lng)
}

/// Um trecho a percorrer: a linha pelas ruas e o previsto.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TripLeg {
    /// `[lng, lat]`, na ordem em que se anda.
    pub line: Vec<LngLat>,
    pub seconds: f64,
    pub meters: f64,
    /// Sem a rota pelas ruas: a linha é só a reta entre os dois pontos. Não dá para saber se o
    /// carro saiu da rota nem grudá-lo nela, então a viagem só mede o que falta pela distância.
    #[serde(default)]
    pub straight: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TripSetup {
    /// Paradas que faltam, na ordem da visita.
    pub stops: Vec<Place>,
    /// Ponto final (o início em ida e volta), se a rota tem um.
    pub final_place: Option<Place>,
    /// Um trecho por destino: as paradas e depois o ponto final.
    pub legs: Vec<TripLeg>,
    pub baseline: Option<TripBaseline>,
    /// Quando a viagem começou (ms).
    pub started_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TripArrival {
    pub id: String,
    /// `true` quando é o último destino: a viagem termina.
    pub last: bool,
}

/// O que a tela mostra depois de cada leitura.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TripUpdate {
    pub status: TripStatus,
    /// Próximo destino (`None` com a viagem concluída).
    pub target_id: Option<String>,
    pub target_distance_m: Option<f64>,
    /// Onde o carro está: colado na linha da rota quando está perto dela.
    pub position: LngLat,
    pub heading: Option<f64>,
    pub remaining_meters: f64,
    pub remaining_seconds: f64,
    /// O que falta só até o próximo destino (metros e segundos).
    pub target_meters: f64,
    pub target_seconds: f64,
    /// Vezes que a rota foi recalculada por desvio.
    pub reroutes: u32,
    /// O que falta do trecho atual, para a tela apagar o que já foi percorrido.
    pub remaining_line: Vec<LngLat>,
    pub off_route: bool,
    /// Vale recalcular a rota a partir da posição (a tela chama o planejador e `set_route`).
    pub reroute: bool,
    pub arrived: Option<TripArrival>,
    /// Perguntar "Seguindo para a próxima parada?": o carro se afastou da parada em que chegou.
    pub leave_prompt: bool,
    pub done_ids: Vec<String>,
    pub summary: Option<TripSummary>,
    /// Metros percorridos até agora.
    pub traveled_meters: f64,
    /// Tempo desde o começo da viagem, em segundos.
    pub elapsed_seconds: f64,
    /// Velocidade entre as duas últimas leituras (km/h), quando dá para saber.
    pub speed_kmh: Option<f64>,
}

pub struct TripSession {
    targets: Vec<Place>,
    /// `true` quando o último destino é o ponto final (e não uma parada).
    has_final: bool,
    legs: Vec<TripLeg>,
    /// Índice do destino atual em `targets`.
    next: usize,
    done: Vec<String>,
    log: TripLog,
    track: TripTrack,
    status: TripStatus,
    baseline: Option<TripBaseline>,
    last_fix: Option<Fix>,
    last_reroute: Option<Fix>,
    off_route_fixes: u32,
    /// Menor distância até o destino atual (para saber se passou direto).
    closest_m: f64,
    summary: Option<TripSummary>,
    /// Distância da parada a partir da qual pergunta se segue (cresce a cada "Ainda não").
    leave_prompt_at_m: f64,
    asking_leave: bool,
    /// Último resultado entregue, para repetir quando uma leitura ruim é descartada.
    last_update: Option<TripUpdate>,
    rejected_fixes: u32,
    /// Direção estável do carro (graus), já suavizada.
    heading: Option<f64>,
    /// Quanto do trecho atual o carro já andou (m): a busca na linha não volta além disto.
    progress_m: f64,
    off_route_since: Option<i64>,
    /// Metros e segundos andados com o carro em movimento: o ritmo real da viagem.
    moving_m: f64,
    moving_s: f64,
    /// Fração que faltava do trecho atual na última leitura (para medir o efeito de uma mudança).
    fraction: f64,
    /// Mudanças de rota feitas pela pessoa durante a viagem.
    changes: Vec<RouteChange>,
}

impl TripSession {
    pub fn new(setup: TripSetup) -> Result<Self, String> {
        let has_final = setup.final_place.is_some();
        let mut targets = setup.stops;
        targets.extend(setup.final_place);
        if targets.is_empty() {
            return Err("Não há paradas pendentes para acompanhar.".into());
        }
        if setup.legs.len() != targets.len() {
            return Err("Cada destino precisa de um trecho.".into());
        }
        Ok(Self {
            targets,
            has_final,
            legs: setup.legs,
            next: 0,
            done: Vec::new(),
            log: new_trip_log(setup.started_at),
            track: new_track(setup.started_at),
            status: TripStatus::Running,
            baseline: setup.baseline,
            last_fix: None,
            last_reroute: None,
            off_route_fixes: 0,
            closest_m: f64::INFINITY,
            summary: None,
            leave_prompt_at_m: LEAVE_PROMPT_M,
            asking_leave: false,
            last_update: None,
            rejected_fixes: 0,
            heading: None,
            progress_m: 0.0,
            off_route_since: None,
            moving_m: 0.0,
            moving_s: 0.0,
            fraction: 1.0,
            changes: Vec::new(),
        })
    }

    pub fn status(&self) -> TripStatus {
        self.status
    }

    /// Mudanças de rota feitas pela pessoa durante a viagem, na ordem.
    pub fn changes(&self) -> &[RouteChange] {
        &self.changes
    }

    pub fn track(&self) -> &TripTrack {
        &self.track
    }

    /// Paradas já concluídas, na ordem (não inclui o ponto final).
    pub fn done_ids(&self) -> &[String] {
        &self.done
    }

    fn stops_done(&self) -> u32 {
        self.done.len() as u32
    }

    /// Nova rota para o que falta (depois de um desvio): um trecho por destino pendente.
    pub fn set_route(&mut self, legs: Vec<TripLeg>) -> Result<(), String> {
        let pending = self.targets.len() - self.next.min(self.targets.len());
        if legs.len() != pending {
            return Err("Cada destino pendente precisa de um trecho.".into());
        }
        self.legs.truncate(self.next);
        self.legs.extend(legs);
        self.off_route_fixes = 0;
        self.off_route_since = None;
        self.progress_m = 0.0;
        self.fraction = 1.0;
        self.track = track_reroute(&self.track);
        Ok(())
    }

    /// Troca o que falta por uma lista nova, quando a pessoa conclui, exclui, inclui ou move
    /// paradas no meio da viagem (nunca o app por conta própria). `stops` e `final_place` são
    /// os destinos pendentes na ordem; `legs` traz um trecho por destino, saindo de onde o carro
    /// está. As paradas que saíram da lista e a pessoa marcou como concluídas (`done_ids`)
    /// contam como feitas nas estatísticas. Erra se não sobra nenhum destino.
    pub fn replace_pending(
        &mut self,
        stops: Vec<Place>,
        final_place: Option<Place>,
        legs: Vec<TripLeg>,
        done_ids: &[String],
    ) -> Result<(), String> {
        let has_final = final_place.is_some();
        let mut targets = stops;
        targets.extend(final_place);
        if targets.is_empty() {
            return Err("Não há paradas pendentes para acompanhar.".into());
        }
        if legs.len() != targets.len() {
            return Err("Cada destino precisa de um trecho.".into());
        }
        // Em "chegou", o destino atual já foi cumprido: o que muda começa depois dele.
        let keep = if self.status == TripStatus::Arrived {
            (self.next + 1).min(self.targets.len())
        } else {
            self.next.min(self.targets.len())
        };
        let current = self.current_target().map(|t| t.id.clone());
        // O que faltava antes da mudança, para medir quanto ela somou ou tirou do previsto.
        let old_ids = self.pending_stop_ids();
        let arrived = self.status == TripStatus::Arrived;
        let old_first = if arrived { self.next + 1 } else { self.next };
        let (old_meters, old_seconds) =
            self.remaining_from(old_first, if arrived { 1.0 } else { self.fraction });
        let old_dwell = self.dwell_seconds_from(old_first);
        let dropped_done: Vec<String> = self.targets[keep..]
            .iter()
            .filter(|old| done_ids.contains(&old.id) && !targets.iter().any(|t| t.id == old.id))
            .map(|old| old.id.clone())
            .collect();
        self.targets.truncate(keep);
        self.legs.truncate(keep);
        self.targets.extend(targets);
        self.legs.extend(legs);
        self.has_final = has_final;
        for id in dropped_done {
            if !self.done.contains(&id) {
                self.done.push(id);
            }
        }
        if self.current_target().map(|t| &t.id) != current.as_ref() {
            // Outro destino: recomeça a medir a aproximação e a posição na linha.
            self.closest_m = f64::INFINITY;
            self.progress_m = 0.0;
        }
        self.fraction = 1.0;
        let new_ids = self.pending_stop_ids();
        let added = new_ids.iter().filter(|id| !old_ids.contains(id)).count() as u32;
        let removed = old_ids.iter().filter(|id| !new_ids.contains(id)).count() as u32;
        if added + removed > 0 {
            let (new_meters, new_seconds) = self.remaining_from(keep, 1.0);
            let new_dwell = self.dwell_seconds_from(keep);
            self.changes.push(RouteChange {
                added,
                removed,
                delta_seconds: (new_seconds + new_dwell) - (old_seconds + old_dwell),
                delta_meters: new_meters - old_meters,
            });
        }
        self.off_route_fixes = 0;
        self.off_route_since = None;
        Ok(())
    }

    /// Ids das paradas que faltam (sem o ponto final), na ordem.
    fn pending_stop_ids(&self) -> Vec<String> {
        let last = self.targets.len().saturating_sub(1);
        let from = if self.status == TripStatus::Arrived {
            self.next + 1
        } else {
            self.next
        };
        self.targets
            .iter()
            .enumerate()
            .skip(from)
            .filter(|(i, _)| !(self.has_final && *i == last))
            .map(|(_, t)| t.id.clone())
            .collect()
    }

    /// Ids dos destinos que faltam (a parada em que chegou e já cumpriu não entra), na ordem.
    pub fn pending_ids(&self) -> Vec<String> {
        let from = if self.status == TripStatus::Arrived {
            self.next + 1
        } else {
            self.next
        };
        self.targets.iter().skip(from).map(|t| t.id.clone()).collect()
    }

    pub fn pause(&mut self, at: i64) {
        if self.status == TripStatus::Running {
            self.log = log_stop(&self.log, at);
            self.track = track_pause(&self.track, at);
            self.status = TripStatus::Paused;
        }
    }

    /// Retoma depois de uma pausa, ou segue para o próximo destino depois de uma chegada.
    pub fn resume(&mut self, at: i64) {
        match self.status {
            TripStatus::Paused => {
                self.log = log_go(&self.log, at);
                self.track = track_resume(&self.track, at);
                self.status = TripStatus::Running;
            }
            TripStatus::Arrived => self.leave(at),
            _ => {}
        }
    }

    /// Encerra a viagem antes do fim e devolve as estatísticas.
    pub fn finish(&mut self, at: i64) -> TripSummary {
        let summary = summarize_trip(&self.log, self.baseline.as_ref(), at, self.stops_done())
            .with_changes(&self.changes);
        self.status = TripStatus::Finished;
        self.summary = Some(summary.clone());
        summary
    }

    /// O resumo da viagem: o já calculado se ela terminou sozinha; senão, encerra agora.
    pub fn summary_or_finish(&mut self, at: i64) -> TripSummary {
        match &self.summary {
            Some(summary) => summary.clone(),
            None => self.finish(at),
        }
    }

    /// Resposta a "Seguindo para a próxima parada?": sim segue; não pergunta de novo após mais ~1 km.
    pub fn answer_leave(&mut self, yes: bool, at: i64) {
        if self.status != TripStatus::Arrived {
            return;
        }
        if yes {
            self.leave(at);
        } else {
            self.asking_leave = false;
            let current_away = self
                .last_fix
                .zip(self.targets.get(self.next))
                .map(|(f, target)| haversine_meters(f.point(), ll(target)))
                .unwrap_or(self.leave_prompt_at_m);
            self.leave_prompt_at_m = current_away.max(self.leave_prompt_at_m) + LEAVE_PROMPT_M;
        }
    }

    fn leave(&mut self, at: i64) {
        self.asking_leave = false;
        self.leave_prompt_at_m = LEAVE_PROMPT_M;
        self.log = log_go(&self.log, at);
        self.track = track_leave(&self.track, at);
        self.next += 1;
        self.closest_m = f64::INFINITY;
        self.off_route_fixes = 0;
        self.off_route_since = None;
        self.progress_m = 0.0;
        self.fraction = 1.0;
        self.status = TripStatus::Running;
    }

    fn current_target(&self) -> Option<&Place> {
        match self.status {
            TripStatus::Finished => None,
            _ => self.targets.get(self.next),
        }
    }

    /// Metros e segundos que faltam a partir do destino `from`; o primeiro trecho conta só a fração que falta.
    fn remaining_from(&self, from: usize, fraction_of_first: f64) -> (f64, f64) {
        let mut meters = 0.0;
        let mut seconds = 0.0;
        for (i, leg) in self.legs.iter().enumerate().skip(from) {
            let f = if i == from { fraction_of_first } else { 1.0 };
            meters += leg.meters * f;
            seconds += leg.seconds * f;
        }
        (meters, seconds)
    }

    /// Aceita a leitura ou a descarta: precisão ruim ou um salto impossível do GPS (de um
    /// quarteirão para outro em um instante) não pode mexer no carro nem disparar recálculo.
    fn accept(&mut self, fix: &Fix) -> bool {
        let Some(last) = self.last_fix else { return true };
        if self.last_update.is_none() {
            return true;
        }
        // Em "Arrived", o motorista pode ter deixado o celular com a tela apagada enquanto saía da
        // parada: não rejeita salto por distância para nunca atrasar o alerta de 1 km.
        if self.status == TripStatus::Arrived && fix.accuracy <= MAX_ACCURACY_M * 2.0 {
            self.rejected_fixes = 0;
            return true;
        }
        let dt = (fix.at - last.at) as f64 / 1000.0;
        let jump = dt > 0.0 && {
            let d = haversine_meters(last.point(), fix.point());
            d > JUMP_MIN_M && d / dt > MAX_SPEED_MS
        };
        if (fix.accuracy > MAX_ACCURACY_M || jump) && self.rejected_fixes < MAX_REJECTED_FIXES {
            self.rejected_fixes += 1;
            return false;
        }
        self.rejected_fixes = 0;
        true
    }

    /// Onde a leitura cai no trecho atual. Procura o carro perto de onde ele já andou (não
    /// salta para outra parte da rota que passa perto) e nunca o faz voltar na linha por
    /// causa do tremido do GPS. Sem a rota pelas ruas, só mede pela distância ao destino.
    fn locate(
        leg: &TripLeg,
        fix: &Fix,
        progress_m: f64,
        hint: Option<f64>,
        moving_heading: Option<f64>,
        dt_s: f64,
    ) -> Option<Located> {
        let point = [fix.lng, fix.lat];
        if leg.straight || leg.line.len() < 2 {
            let (first, last) = (*leg.line.first()?, *leg.line.last()?);
            let total = distance_m(first, last).max(1.0);
            return Some(Located {
                progress_m: None,
                position: None,
                off: false,
                fraction: (distance_m(point, last) / total).clamp(0.0, 1.0),
                remaining_line: vec![point, last],
                bearing: None,
            });
        }
        let ahead = PROGRESS_AHEAD_M + 40.0 * dt_s.clamp(0.0, 60.0);
        let local = project_on_line_in(
            point,
            &leg.line,
            hint,
            Some((progress_m - PROGRESS_BACK_M, progress_m + ahead)),
        );
        let chosen = match &local {
            Some(l) if !is_off_route(l.distance_m, fix.accuracy) => local.clone(),
            _ => {
                let global = project_on_line_in(point, &leg.line, hint, None);
                match global {
                    // Pulou um pedaço da rota (GPS ausente por um tempo): vale se está à frente.
                    Some(g)
                        if !is_off_route(g.distance_m, fix.accuracy)
                            && g.along_m >= progress_m - PROGRESS_BACK_M =>
                    {
                        Some(g)
                    }
                    other => local.or(other),
                }
            }
        };
        let raw = chosen?;
        // Se a projeção bateu no fim do segmento (a esquina que o carro acabou de passar reto),
        // a direção da rota dali em diante já é a do segmento seguinte.
        let onward_bearing = if raw.index + 2 < leg.line.len()
            && distance_m(raw.point, leg.line[raw.index + 1]) < 1.0
        {
            let next_a = leg.line[raw.index + 1];
            let next_b = leg.line[raw.index + 2];
            if next_a != next_b {
                bearing_deg(next_a, next_b)
            } else {
                raw.bearing
            }
        } else {
            raw.bearing
        };
        let diverging =
            moving_heading.is_some_and(|h| angle_delta(onward_bearing, h).abs() > DIVERGE_ANGLE_DEG);
        let diverged_off = diverging && raw.distance_m > DIVERGE_OFF_M && fix.accuracy <= 35.0;
        let off = is_off_route(raw.distance_m, fix.accuracy) || diverged_off;
        let held: Projection = if !off && raw.along_m < progress_m {
            projection_at(&leg.line, progress_m, &raw)
        } else {
            raw.clone()
        };
        let snapped = raw.distance_m <= snap_radius(fix.accuracy)
            && !(diverging && raw.distance_m > DIVERGE_UNSNAP_M);
        Some(Located {
            progress_m: (!off && !(diverging && raw.distance_m > DIVERGE_UNSNAP_M))
                .then(|| held.along_m.max(progress_m)),
            position: snapped.then_some(held.point),
            off,
            fraction: remaining_fraction(&held),
            remaining_line: remaining_line(&leg.line, &held),
            // Colado na rota, a seta segue a direção da via mesmo que o GPS/bússola discorde por ruído
            // (curvas, rotatórias, parado em semáforo): só deixa de valer ao sair da rota de verdade.
            bearing: (snapped && !off && !raw.against).then_some(held.bearing),
        })
    }

    /// Quanto o tempo previsto deve ser multiplicado, a partir do ritmo real do carro. Nos
    /// primeiros metros vale só o previsto; depois o ritmo observado ganha peso até 70%.
    fn pace_multiplier(&self, planned_ms: f64) -> f64 {
        if self.moving_m < PACE_MIN_M
            || self.moving_s < PACE_MIN_S
            || planned_ms.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater)
        {
            return 1.0;
        }
        // Parar em semáforos não entra na conta de "em movimento": desconta um pouco.
        let observed = self.moving_m / self.moving_s * 0.9;
        let weight = (self.moving_m / (self.moving_m + PACE_HALF_M)).min(PACE_MAX_WEIGHT);
        let ratio = (observed / planned_ms).clamp(0.4, 2.5);
        1.0 / ((1.0 - weight) + weight * ratio)
    }

    /// Segundos de permanência nas paradas de `from` em diante (a última parada da rota não conta).
    fn dwell_seconds_from(&self, from: usize) -> f64 {
        let last = self.targets.len().saturating_sub(1);
        self.targets
            .iter()
            .enumerate()
            .skip(from)
            .filter(|(i, _)| *i != last)
            .map(|(_, t)| t.dwell_minutes.max(0.0) * 60.0)
            .sum()
    }

    /// Processa uma leitura do GPS e devolve o que a tela mostra.
    pub fn update(&mut self, fix: Fix) -> TripUpdate {
        if !self.accept(&fix) {
            if let Some(mut repeated) = self.last_update.clone() {
                repeated.status = self.status;
                return repeated;
            }
        }
        let previous = self.last_fix;
        let dt_s = previous.map_or(0.0, |l| ((fix.at - l.at) as f64 / 1000.0).max(0.0));
        let step_m = previous.map_or(0.0, |l| haversine_meters(l.point(), fix.point()));
        let walking = dt_s > 0.0 && step_m >= 8.0_f64.max(fix.accuracy * 0.5) && step_m / dt_s >= MOVING_MS;
        if self.status == TripStatus::Running && walking && dt_s <= 15.0 {
            self.moving_m += step_m;
            self.moving_s += dt_s;
        }
        let displacement_heading = previous
            .filter(|_| walking && step_m >= HEADING_MIN_MOVE_M.max(fix.accuracy * 0.5))
            .map(|l| bearing_deg([l.lng, l.lat], [fix.lng, fix.lat]));
        // A direção do próprio aparelho vale com o carro andando de verdade (parado, o GPS inventa).
        let device_heading = fix
            .heading
            .filter(|h| h.is_finite() && walking && step_m / dt_s >= 3.0)
            .map(|h| h.rem_euclid(360.0));
        let displacement_heading = device_heading.or(displacement_heading);
        let mut route_bearing: Option<f64> = None;
        let mut arrived = None;
        let mut off_route = false;
        let mut reroute = false;
        let mut remaining_line_out: Vec<LngLat> = Vec::new();
        let mut position = [fix.lng, fix.lat];
        let mut fraction = 1.0;

        match self.status {
            TripStatus::Running => {
                self.log = log_fix(&self.log, &fix);
                self.track = track_fix(&self.track, &fix);
                if let Some(target) = self.targets.get(self.next).cloned() {
                    let distance = haversine_meters(fix.point(), ll(&target));
                    self.closest_m = self.closest_m.min(distance);
                    if has_arrived(&fix, ll(&target)) || has_passed(self.closest_m, distance) {
                        let last = self.next + 1 == self.targets.len();
                        self.log = log_stop(&self.log, fix.at);
                        self.track = track_arrive(&self.track, fix.at);
                        let is_stop = !(last && self.has_final);
                        if is_stop {
                            self.done.push(target.id.clone());
                        }
                        arrived = Some(TripArrival {
                            id: target.id.clone(),
                            last,
                        });
                        if last {
                            let summary =
                                summarize_trip(&self.log, self.baseline.as_ref(), fix.at, self.stops_done())
                                    .with_changes(&self.changes);
                            self.summary = Some(summary);
                            self.status = TripStatus::Finished;
                        } else {
                            self.status = TripStatus::Arrived;
                            self.asking_leave = false;
                            self.leave_prompt_at_m = LEAVE_PROMPT_M;
                        }
                    } else if let Some(loc) = self.legs.get(self.next).and_then(|leg| {
                        Self::locate(leg, &fix, self.progress_m, self.heading, displacement_heading, dt_s)
                    }) {
                        if let Some(p) = loc.progress_m {
                            self.progress_m = p;
                        }
                        if loc.off {
                            self.off_route_fixes += 1;
                            self.off_route_since.get_or_insert(fix.at);
                        } else {
                            self.off_route_fixes = 0;
                            self.off_route_since = None;
                        }
                        // Um salto isolado do GPS não é desvio: só avisa depois de leituras seguidas.
                        off_route = loc.off && self.off_route_fixes >= 2;
                        if let Some(p) = loc.position {
                            position = p;
                        }
                        fraction = loc.fraction;
                        self.fraction = loc.fraction;
                        remaining_line_out = loc.remaining_line;
                        route_bearing = loc.bearing;
                        let lasting = self.off_route_fixes >= OFF_ROUTE_MIN_FIXES
                            && self
                                .off_route_since
                                .is_some_and(|since| fix.at - since >= OFF_ROUTE_MIN_MS);
                        if lasting && should_reroute(self.last_reroute.as_ref(), &fix, self.off_route_fixes) {
                            reroute = true;
                            self.last_reroute = Some(fix);
                            self.off_route_fixes = 0;
                            self.off_route_since = None;
                        }
                    }
                }
            }
            TripStatus::Arrived => {
                // Longe da parada em que chegou: pergunta se já está seguindo para a próxima.
                if let Some(target) = self.targets.get(self.next) {
                    if haversine_meters(fix.point(), ll(target)) >= self.leave_prompt_at_m {
                        self.asking_leave = true;
                    }
                }
            }
            TripStatus::Paused | TripStatus::Finished => {}
        }

        // Direção estável: a da via quando o carro está colado nela; senão, a do deslocamento.
        self.heading = match (self.heading, route_bearing.or(displacement_heading)) {
            // Sem a via como guia, só acompanha o GPS/bússola se a mudança passar da tolerância:
            // oscilações pequenas não giram a seta.
            (Some(old), Some(new)) if route_bearing.is_none() && angle_delta(old, new).abs() < HEADING_DEADBAND_DEG => {
                Some(old)
            }
            (Some(old), Some(new)) => Some(lerp_angle(old, new, HEADING_BLEND)),
            (None, Some(new)) => Some(new),
            (old, None) => old,
        };
        // Giro brusco (retorno): a suavização atrasaria a seta, então vale a direção nova.
        if let (Some(h), Some(new)) = (self.heading, route_bearing.or(displacement_heading)) {
            if angle_delta(h, new).abs() > 150.0 {
                self.heading = Some(new);
            }
        }

        let speed_kmh = previous.and_then(|last| {
            let dt = fix.at - last.at;
            (dt > 0 && dt <= MAX_SPEED_GAP_MS).then(|| step_m / (dt as f64 / 1000.0) * 3.6)
        });
        self.last_fix = Some(fix);

        let from = if self.status == TripStatus::Arrived {
            self.next + 1
        } else {
            self.next
        };
        let planned_ms = {
            let (meters, seconds): (f64, f64) = self
                .legs
                .iter()
                .skip(from)
                .fold((0.0, 0.0), |(m, s), leg| (m + leg.meters, s + leg.seconds));
            if seconds > 0.0 {
                meters / seconds
            } else {
                0.0
            }
        };
        let pace = self.pace_multiplier(planned_ms);
        let (remaining_meters, remaining_seconds) = if self.status == TripStatus::Finished {
            (0.0, 0.0)
        } else {
            let (meters, seconds) = self.remaining_from(from, if from == self.next { fraction } else { 1.0 });
            (meters, seconds * pace + self.dwell_seconds_from(from))
        };
        let (target_meters, target_seconds) = match (self.status, self.legs.get(from)) {
            (TripStatus::Running | TripStatus::Paused, Some(leg)) => {
                (leg.meters * fraction, leg.seconds * fraction * pace)
            }
            (TripStatus::Arrived, Some(leg)) => (leg.meters, leg.seconds * pace),
            _ => (0.0, 0.0),
        };
        let target = match self.status {
            TripStatus::Finished => None,
            _ => self.targets.get(from),
        };
        let update = TripUpdate {
            status: self.status,
            target_id: target.map(|t| t.id.clone()),
            target_distance_m: target.map(|t| haversine_meters(fix.point(), ll(t))),
            position,
            heading: self.heading,
            remaining_meters,
            remaining_seconds,
            target_meters,
            target_seconds,
            reroutes: self.track.reroutes,
            remaining_line: remaining_line_out,
            off_route,
            reroute,
            arrived,
            leave_prompt: self.asking_leave && self.status == TripStatus::Arrived,
            done_ids: self.done.clone(),
            summary: self.summary.clone(),
            traveled_meters: self.log.meters,
            elapsed_seconds: ((fix.at - self.log.started_at) as f64 / 1000.0).max(0.0),
            speed_kmh,
        };
        self.last_update = Some(update.clone());
        update
    }
}

/// Onde o carro está no trecho atual (ver `TripSession::locate`).
struct Located {
    /// Quanto do trecho já andou, quando a leitura bate com a rota.
    progress_m: Option<f64>,
    /// Posição colada na linha, quando está perto o bastante dela.
    position: Option<LngLat>,
    off: bool,
    fraction: f64,
    remaining_line: Vec<LngLat>,
    /// Direção da via, quando o carro anda no sentido dela.
    bearing: Option<f64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(id: &str, lat: f64) -> Place {
        Place {
            id: id.into(),
            lat,
            lng: 0.0,
            dwell_minutes: 0.0,
        }
    }

    fn leg(from_lat: f64, to_lat: f64) -> TripLeg {
        let meters = (to_lat - from_lat).abs() * 111_195.0;
        TripLeg {
            line: vec![[0.0, from_lat], [0.0, to_lat]],
            seconds: meters / 10.0,
            meters,
            straight: false,
        }
    }

    /// Início em 0, parada S1 em 0.01, parada S2 em 0.02 e volta ao início.
    fn session() -> TripSession {
        TripSession::new(TripSetup {
            stops: vec![place("S1", 0.01), place("S2", 0.02)],
            final_place: Some(place("A", 0.0)),
            legs: vec![leg(0.0, 0.01), leg(0.01, 0.02), leg(0.02, 0.0)],
            baseline: Some(TripBaseline {
                seconds: 6_000.0,
                arrive_at: 6_000_000,
                meters: 4_400.0,
            }),
            started_at: 0,
        })
        .unwrap()
    }

    fn fix(lat: f64, at: i64) -> Fix {
        Fix::new(lat, 0.0, at, 10.0)
    }

    #[test]
    fn sem_destino_ou_trecho_recusa() {
        let vazio = TripSetup {
            stops: vec![],
            final_place: None,
            legs: vec![],
            baseline: None,
            started_at: 0,
        };
        assert!(TripSession::new(vazio).is_err());
        let sem_trecho = TripSetup {
            stops: vec![place("S1", 0.01)],
            final_place: None,
            legs: vec![],
            baseline: None,
            started_at: 0,
        };
        assert!(TripSession::new(sem_trecho).is_err());
    }

    #[test]
    fn andando_mostra_o_destino_e_o_que_falta() {
        let mut s = session();
        let u = s.update(fix(0.005, 10_000));
        assert_eq!(u.status, TripStatus::Running);
        assert_eq!(u.target_id.as_deref(), Some("S1"));
        // Metade do primeiro trecho + os dois outros.
        let total = 0.01 * 111_195.0 * 2.0 + 0.02 * 111_195.0;
        assert!((u.remaining_meters - (total - 0.005 * 111_195.0)).abs() < 5.0);
        assert!(!u.off_route && !u.reroute);
        assert!(u.remaining_line.len() >= 2);
    }

    #[test]
    fn chegar_na_parada_conclui_e_sair_segue_para_a_proxima() {
        let mut s = session();
        let u = s.update(fix(0.01, 20_000));
        assert_eq!(u.status, TripStatus::Arrived);
        assert_eq!(
            u.arrived,
            Some(TripArrival {
                id: "S1".into(),
                last: false
            })
        );
        assert_eq!(u.done_ids, ["S1"]);
        // Manobrando perto da parada: continua em "chegou", sem perguntar nada.
        let u = s.update(fix(0.0115, 30_000));
        assert_eq!(u.status, TripStatus::Arrived);
        assert!(!u.leave_prompt);
        // A mais de 1 km: pergunta se está seguindo para a próxima.
        let u = s.update(fix(0.0195, 100_000));
        assert_eq!(u.status, TripStatus::Arrived);
        assert!(u.leave_prompt);
        // "Sim, seguindo": o próximo destino é S2.
        s.answer_leave(true, 101_000);
        let u = s.update(fix(0.0196, 102_000));
        assert_eq!(u.status, TripStatus::Running);
        assert_eq!(u.target_id.as_deref(), Some("S2"));
        assert!(!u.leave_prompt);
    }

    #[test]
    fn ainda_nao_pergunta_de_novo_so_mais_adiante() {
        let mut s = session();
        s.update(fix(0.01, 20_000));
        assert!(s.update(fix(0.0195, 100_000)).leave_prompt);
        s.answer_leave(false, 101_000);
        // Logo depois não pergunta; só depois de mais 1 km.
        assert!(!s.update(fix(0.0196, 102_000)).leave_prompt);
        let u = s.update(fix(0.0285, 160_000));
        assert!(u.leave_prompt);
        assert_eq!(u.status, TripStatus::Arrived);
    }

    #[test]
    fn velocidade_e_percurso_vem_das_leituras() {
        let mut s = session();
        assert!(s.update(fix(0.001, 0)).speed_kmh.is_none());
        let u = s.update(fix(0.002, 10_000));
        // 111 m em 10 s = ~40 km/h.
        assert!((u.speed_kmh.unwrap() - 40.0).abs() < 1.0);
        assert!(u.traveled_meters > 100.0);
        // Até o próximo destino falta o primeiro trecho (1.1 km) menos o que já andou.
        assert!(u.target_meters > 800.0 && u.target_meters < 1_000.0);
        assert_eq!(u.reroutes, 0);
        assert_eq!(u.elapsed_seconds, 10.0);
        // Leituras muito espaçadas não dão velocidade.
        assert!(s.update(fix(0.003, 200_000)).speed_kmh.is_none());
    }

    #[test]
    fn retomar_depois_de_chegar_segue_sem_esperar_o_afastamento() {
        let mut s = session();
        s.update(fix(0.01, 20_000));
        s.resume(25_000);
        assert_eq!(s.status(), TripStatus::Running);
        assert_eq!(s.update(fix(0.0101, 26_000)).target_id.as_deref(), Some("S2"));
    }

    #[test]
    fn chegar_no_ponto_final_encerra_com_as_estatisticas() {
        let mut s = session();
        s.update(fix(0.01, 20_000));
        s.resume(30_000);
        s.update(fix(0.02, 100_000));
        s.resume(110_000);
        let u = s.update(fix(0.0, 600_000));
        assert_eq!(u.status, TripStatus::Finished);
        assert_eq!(
            u.arrived,
            Some(TripArrival {
                id: "A".into(),
                last: true
            })
        );
        assert_eq!(u.done_ids, ["S1", "S2"]);
        let summary = u.summary.unwrap();
        assert_eq!(summary.stops_done, 2);
        assert_eq!(summary.actual_seconds, 600.0);
        assert_eq!(u.remaining_meters, 0.0);
        assert!(u.target_id.is_none());
    }

    #[test]
    fn sem_ponto_final_a_ultima_parada_termina_a_viagem() {
        let mut s = TripSession::new(TripSetup {
            stops: vec![place("S1", 0.01)],
            final_place: None,
            legs: vec![leg(0.0, 0.01)],
            baseline: None,
            started_at: 0,
        })
        .unwrap();
        let u = s.update(fix(0.01, 50_000));
        assert_eq!(u.status, TripStatus::Finished);
        assert_eq!(u.done_ids, ["S1"]);
    }

    #[test]
    fn duas_leituras_fora_da_rota_pedem_recalculo() {
        let mut s = session();
        let longe = |at| Fix::new(0.005, 0.01, at, 10.0); // ~1.1 km ao lado da via
                                                          // Uma leitura fora da rota não basta (pode ser um salto do GPS).
        let u = s.update(longe(100_000));
        assert!(!u.off_route && !u.reroute);
        let u = s.update(longe(104_000));
        assert!(u.off_route && !u.reroute);
        // Só depois de leituras seguidas por alguns segundos pede recálculo.
        let u = s.update(longe(110_000));
        assert!(u.off_route && u.reroute);
        // Logo depois não pede de novo (intervalo mínimo).
        assert!(!s.update(longe(115_000)).reroute);
        // A nova rota troca os trechos que faltam.
        assert!(s.set_route(vec![leg(0.005, 0.01)]).is_err());
        s.set_route(vec![leg(0.005, 0.01), leg(0.01, 0.02), leg(0.02, 0.0)])
            .unwrap();
        assert_eq!(s.track().reroutes, 1);
        assert!(!s.update(fix(0.006, 150_000)).off_route);
    }

    #[test]
    fn pausar_e_retomar() {
        let mut s = session();
        s.pause(1_000);
        assert_eq!(s.status(), TripStatus::Paused);
        // Pausada, uma leitura não conclui nada.
        assert_eq!(s.update(fix(0.01, 2_000)).status, TripStatus::Paused);
        s.resume(5_000);
        assert_eq!(s.status(), TripStatus::Running);
        assert_eq!(s.track().pauses, 1);
        assert_eq!(s.track().paused_ms, 4_000);
    }

    #[test]
    fn encerrar_antes_do_fim_devolve_o_resumo() {
        let mut s = session();
        s.update(fix(0.01, 20_000));
        let summary = s.finish(90_000);
        assert_eq!(summary.stops_done, 1);
        assert_eq!(s.status(), TripStatus::Finished);
    }

    /// Uma via reta para o norte, com 11 km, e um carro com o GPS no ritmo de `ms` m/s.
    fn long_session(straight: bool) -> TripSession {
        let meters = 0.1 * 111_195.0;
        TripSession::new(TripSetup {
            stops: vec![place("S1", 0.1)],
            final_place: None,
            legs: vec![TripLeg {
                line: vec![[0.0, 0.0], [0.0, 0.05], [0.0, 0.1]],
                seconds: meters / 10.0,
                meters,
                straight,
            }],
            baseline: None,
            started_at: 0,
        })
        .unwrap()
    }

    #[test]
    fn leitura_com_precisao_ruim_e_descartada_mas_nao_para_de_vez() {
        let mut s = long_session(false);
        let first = s.update(fix(0.001, 0));
        let ruim = |at| Fix::new(0.004, 0.0005, at, 200.0);
        // Quatro leituras ruins seguidas repetem a posição anterior...
        for i in 1..=4 {
            let u = s.update(ruim(i * 3_000));
            assert_eq!(u.position, first.position);
        }
        // ...e a quinta é aceita, para o app não ficar cego num túnel.
        assert_ne!(s.update(ruim(15_000)).position, first.position);
    }

    #[test]
    fn salto_impossivel_do_gps_e_ignorado() {
        let mut s = long_session(false);
        s.update(fix(0.001, 0));
        s.update(fix(0.0012, 3_000));
        // 2 km de uma leitura para a outra em 3 s: o GPS pulou.
        let u = s.update(fix(0.02, 6_000));
        assert!(u.position[1] < 0.003, "{:?}", u.position);
        assert!(!u.off_route);
        // Voltando ao normal, segue de onde estava.
        let u = s.update(fix(0.0014, 9_000));
        assert!(u.position[1] > 0.0013 && u.position[1] < 0.002);
    }

    #[test]
    fn a_direcao_segue_a_via_e_nao_gira_com_o_tremido() {
        let mut s = long_session(false);
        // O carro sobe a via com o GPS tremendo para os lados (±8 m).
        let mut headings = Vec::new();
        for i in 0..14 {
            let wobble = if i % 2 == 0 { 0.00007 } else { -0.00007 };
            let u = s.update(Fix::new(
                0.001 + f64::from(i) * 0.0006,
                wobble,
                i64::from(i) * 3_000,
                12.0,
            ));
            if i >= 2 {
                headings.push(u.heading.unwrap());
            }
        }
        for h in headings {
            assert!(h < 8.0 || h > 352.0, "direção girou: {h}");
        }
    }

    #[test]
    fn bussola_errada_colado_na_via_nao_tira_a_seta_da_rota() {
        let mut s = long_session(false);
        // O carro sobe a via (norte), mas a bússola do aparelho acusa leste: ruído, não a direção real.
        let mut headings = Vec::new();
        for i in 0..14 {
            let mut f = Fix::new(0.001 + f64::from(i) * 0.0006, 0.00003, i64::from(i) * 3_000, 8.0);
            f.heading = Some(90.0);
            let u = s.update(f);
            if i >= 3 {
                headings.push(u.heading.unwrap());
            }
        }
        for h in headings {
            assert!(h < 10.0 || h > 350.0, "a seta saiu da rota: {h}");
        }
    }

    #[test]
    fn o_carro_nao_anda_para_tras_na_linha_com_o_tremido() {
        let mut s = long_session(false);
        s.update(fix(0.005, 0));
        let u = s.update(fix(0.00495, 3_000)); // ~5 m atrás
        assert!(u.position[1] >= 0.005 - 1e-9, "{:?}", u.position);
        let u = s.update(fix(0.00505, 6_000));
        assert!(u.position[1] >= 0.005);
    }

    #[test]
    fn sem_a_rota_pelas_ruas_nao_acusa_desvio_e_mede_pela_distancia() {
        let mut s = long_session(true);
        // A estrada real faz curvas: o carro está bem ao lado da reta, e isso não é desvio.
        let lado = |lat, at| Fix::new(lat, 0.004, at, 10.0);
        let mut last = s.update(lado(0.01, 0));
        for (i, lat) in [0.012, 0.014, 0.016, 0.018].iter().enumerate() {
            last = s.update(lado(*lat, (i as i64 + 1) * 10_000));
            assert!(!last.off_route && !last.reroute);
        }
        // Falta cerca de 82% do trecho (0.082° de 0.1°), pela distância ao destino.
        assert!(
            (last.remaining_meters / (0.1 * 111_195.0) - 0.82).abs() < 0.03,
            "{}",
            last.remaining_meters
        );
        // O carro aparece onde o GPS diz, sem ser puxado para a reta.
        assert!((last.position[0] - 0.004).abs() < 1e-9);
    }

    #[test]
    fn o_tempo_se_ajusta_ao_ritmo_real_do_carro() {
        let planned_total = 0.1 * 111_195.0 / 10.0; // 10 m/s previstos
        let mut s = long_session(false);
        // Anda a 20 m/s (72 km/h): uma leitura de 5 em 5 s, 100 m cada.
        let mut u = s.update(fix(0.0, 0));
        for i in 1..=12 {
            u = s.update(fix(f64::from(i) * 0.0009, i64::from(i) * 5_000));
        }
        let fraction = u.target_meters / (0.1 * 111_195.0);
        let naive = planned_total * fraction;
        // O carro anda o dobro do previsto: o que falta tem de ser bem menos que o previsto.
        assert!(u.target_seconds < naive * 0.9, "{} vs {naive}", u.target_seconds);
        assert!(u.target_seconds > naive * 0.5, "{} vs {naive}", u.target_seconds);
        // Parado, no começo, vale o previsto.
        let mut fresh = long_session(false);
        let f = fresh.update(fix(0.0, 0));
        assert!((f.target_seconds - planned_total).abs() < 5.0);
    }

    #[test]
    fn o_tempo_total_inclui_a_permanencia_nas_paradas_que_faltam() {
        let mut stop = place("S1", 0.01);
        stop.dwell_minutes = 10.0;
        let mut s = TripSession::new(TripSetup {
            stops: vec![stop, place("S2", 0.02)],
            final_place: None,
            legs: vec![leg(0.0, 0.01), leg(0.01, 0.02)],
            baseline: None,
            started_at: 0,
        })
        .unwrap();
        let u = s.update(fix(0.0, 0));
        // Dois trechos de ~111 s cada e 10 min na primeira parada (a última não conta).
        assert!(
            (u.remaining_seconds - (2.0 * 111.195 * 10.0 / 10.0 + 600.0)).abs() < 5.0,
            "{}",
            u.remaining_seconds
        );
        // Até a próxima parada não entra a permanência dela.
        assert!((u.target_seconds - 111.195 * 10.0 / 10.0 * 1.0).abs() < 5.0);
    }

    fn sub(id: &str, lat: f64) -> Place {
        place(id, lat)
    }

    #[test]
    fn trocar_os_pendentes_conclui_na_mao_exclui_e_inclui_paradas() {
        let mut s = session();
        s.update(fix(0.001, 0));
        assert_eq!(s.pending_ids(), ["S1", "S2", "A"]);
        // A pessoa marca S1 (o destino atual) como concluída sem ter chegado: sobram S2 e A.
        s.replace_pending(
            vec![sub("S2", 0.02)],
            Some(sub("A", 0.0)),
            vec![leg(0.001, 0.02), leg(0.02, 0.0)],
            &["S1".to_string()],
        )
        .unwrap();
        assert_eq!(s.pending_ids(), ["S2", "A"]);
        assert_eq!(s.done_ids(), ["S1"]);
        let u = s.update(fix(0.002, 3_000));
        assert_eq!(u.target_id.as_deref(), Some("S2"));
        assert_eq!(u.done_ids, ["S1"]);
        // Uma parada nova entra depois das que já estavam (a tela manda a ordem).
        s.replace_pending(
            vec![sub("S2", 0.02), sub("N", 0.03)],
            Some(sub("A", 0.0)),
            vec![leg(0.002, 0.02), leg(0.02, 0.03), leg(0.03, 0.0)],
            &["S1".to_string()],
        )
        .unwrap();
        assert_eq!(s.pending_ids(), ["S2", "N", "A"]);
        // Excluir (não está em done_ids) não conta como feita.
        s.replace_pending(
            vec![sub("N", 0.03)],
            Some(sub("A", 0.0)),
            vec![leg(0.002, 0.03), leg(0.03, 0.0)],
            &["S1".to_string()],
        )
        .unwrap();
        assert_eq!(s.done_ids(), ["S1"]);
        assert_eq!(s.update(fix(0.003, 6_000)).target_id.as_deref(), Some("N"));
        // Sem nenhum destino ou com trechos a menos, recusa e nada muda.
        assert!(s.replace_pending(vec![], None, vec![], &[]).is_err());
        assert!(s
            .replace_pending(vec![sub("N", 0.03)], None, vec![], &[])
            .is_err());
        assert_eq!(s.pending_ids(), ["N", "A"]);
    }

    #[test]
    fn cada_mudanca_de_paradas_vira_um_aditivo_ao_previsto() {
        let mut s = session();
        s.update(fix(0.0, 0));
        // Incluir uma parada nova (N) antes do fim soma tempo e distância.
        s.replace_pending(
            vec![sub("S1", 0.01), sub("S2", 0.02), sub("N", 0.03)],
            Some(sub("A", 0.0)),
            vec![leg(0.0, 0.01), leg(0.01, 0.02), leg(0.02, 0.03), leg(0.03, 0.0)],
            &[],
        )
        .unwrap();
        let first = s.changes()[0];
        assert_eq!((first.added, first.removed), (1, 0));
        assert!(first.delta_seconds > 0.0 && first.delta_meters > 0.0);
        // Concluir S1 na mão tira o trecho dele do que faltava.
        s.replace_pending(
            vec![sub("S2", 0.02), sub("N", 0.03)],
            Some(sub("A", 0.0)),
            vec![leg(0.0, 0.015), leg(0.02, 0.03), leg(0.03, 0.0)],
            &["S1".to_string()],
        )
        .unwrap();
        let second = s.changes()[1];
        assert_eq!((second.added, second.removed), (0, 1));
        assert!(second.delta_seconds < 0.0 && second.delta_meters < 0.0);
        // Só reordenar não é mudança de rota.
        s.replace_pending(
            vec![sub("N", 0.03), sub("S2", 0.02)],
            Some(sub("A", 0.0)),
            vec![leg(0.0, 0.03), leg(0.03, 0.02), leg(0.02, 0.0)],
            &[],
        )
        .unwrap();
        assert_eq!(s.changes().len(), 2);
        // O resumo final carrega as mudanças e o previsto ajustado.
        let summary = s.finish(100_000);
        assert_eq!(summary.changes.len(), 2);
        assert_eq!(
            summary.adjusted_planned_seconds,
            Some((6_000.0_f64 + first.delta_seconds + second.delta_seconds).round())
        );
    }

    #[test]
    fn trocar_os_pendentes_parado_numa_parada_mantem_a_parada_cumprida() {
        let mut s = session();
        s.update(fix(0.01, 20_000));
        assert_eq!(s.status(), TripStatus::Arrived);
        assert_eq!(s.pending_ids(), ["S2", "A"]);
        // Estando em S1, a pessoa conclui S2 na mão: segue direto para o ponto final.
        s.replace_pending(
            vec![],
            Some(sub("A", 0.0)),
            vec![leg(0.01, 0.0)],
            &["S2".to_string()],
        )
        .unwrap();
        assert_eq!(s.pending_ids(), ["A"]);
        assert_eq!(s.done_ids(), ["S1", "S2"]);
        s.resume(30_000);
        assert_eq!(s.update(fix(0.0099, 31_000)).target_id.as_deref(), Some("A"));
    }

    #[test]
    fn ao_chegar_numa_parada_proxima_ja_mostra_o_destino_seguinte_ou_final() {
        let mut s = session();
        // Chegou em S1: "arrived" é S1, mas "target_id" (Próxima) já é S2, com distância e tempo até S2.
        let u1 = s.update(fix(0.01, 20_000));
        assert_eq!(u1.status, TripStatus::Arrived);
        assert_eq!(u1.arrived.as_ref().map(|a| a.id.as_str()), Some("S1"));
        assert_eq!(u1.target_id.as_deref(), Some("S2"));
        assert!(u1.target_meters > 900.0 && u1.target_seconds > 90.0);

        // Retomou e chegou em S2 (última parada antes da volta ao início A): "Próxima" é o destino final A.
        s.resume(25_000);
        let u2 = s.update(fix(0.02, 100_000));
        assert_eq!(u2.status, TripStatus::Arrived);
        assert_eq!(u2.arrived.as_ref().map(|a| a.id.as_str()), Some("S2"));
        assert_eq!(u2.target_id.as_deref(), Some("A"));
        assert!(u2.target_meters > 1_800.0 && u2.target_seconds > 180.0);
    }

    #[test]
    fn passar_reto_numa_curva_mantem_a_direcao_real_do_carro_e_recalcula_rapido() {
        // Rota sobe para o norte até 0.005 e vira 90° a oeste; o carro segue reto para o norte.
        let curva = TripLeg {
            line: vec![[0.0, 0.0], [0.0, 0.005], [-0.01, 0.005]],
            seconds: 180.0,
            meters: 1_700.0,
            straight: false,
        };
        let mut s = TripSession::new(TripSetup {
            stops: vec![Place {
                id: "Oeste".into(),
                lat: 0.005,
                lng: -0.01,
                dwell_minutes: 0.0,
            }],
            final_place: None,
            legs: vec![curva],
            baseline: None,
            started_at: 0,
        })
        .unwrap();

        s.update(fix(0.0040, 0));
        s.update(fix(0.0048, 4_000));
        // Passou da curva indo reto para o norte (~33 m, ~55 m, ~77 m, ~100 m além da conversão):
        let u1 = s.update(fix(0.0053, 6_000));
        let u2 = s.update(fix(0.0055, 7_500));
        let u3 = s.update(fix(0.0057, 9_500));
        // A seta continua apontando para o norte (0°), sem girar para oeste (270°).
        for u in [&u1, &u2, &u3] {
            let h = u.heading.unwrap();
            assert!(h < 20.0 || h > 340.0, "seta girou indevidamente: {h}");
        }
        assert!(u3.off_route && u3.reroute);
    }

    #[test]
    fn responder_ainda_nao_soma_mais_1km_a_partir_da_distancia_atual() {
        let mut s = session();
        // Chega em S1 (lat = 0.01).
        let u1 = s.update(fix(0.01, 10_000));
        assert_eq!(u1.status, TripStatus::Arrived);
        assert!(!u1.leave_prompt);

        // Afasta-se ~2.2 km de S1 (lat = 0.03): dispara o alerta de saída.
        let u2 = s.update(fix(0.03, 40_000));
        assert!(u2.leave_prompt);

        // Motorista responde "Ainda não" já estando a ~2.2 km: não deve perguntar de novo logo a 2.3 km,
        // e sim só depois de se afastar mais ~1 km (~3.2 km -> lat ~ 0.039).
        s.answer_leave(false, 41_000);
        let u3 = s.update(fix(0.031, 45_000));
        assert!(!u3.leave_prompt);

        let u4 = s.update(fix(0.04, 80_000));
        assert!(u4.leave_prompt);
    }
}
