//! Regras comuns das cadeias de provedores: tempo limite por tentativa, uma
//! nova tentativa e *circuit breaker* simples (pula o provedor por 60 s depois
//! de 3 falhas seguidas). Port de `src/lib/server/resilience.ts` do site.

use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::Mutex as AsyncMutex;
use tokio::time::Instant;

/// Resultado de uma tentativa de chamada a um provedor.
#[derive(Debug)]
pub enum Attempt<D> {
    /// Resposta definitiva do provedor (ex.: "não existe caminho"). Não é
    /// falha: não tem nova tentativa, não abre o circuito e não passa para o
    /// próximo provedor.
    Definitive(D),
    /// Falha comum (rede, tempo esgotado, resposta inválida).
    Failed(String),
}

#[derive(Debug, PartialEq, Eq)]
pub enum CallError<D> {
    Definitive(D),
    /// Falhou depois das tentativas.
    Failed(String),
    /// O provedor está em pausa depois de falhas seguidas.
    CircuitOpen(String),
}

impl<D> CallError<D> {
    pub fn message(&self) -> String {
        match self {
            Self::Definitive(_) => "resposta definitiva do provedor".into(),
            Self::Failed(m) => m.clone(),
            Self::CircuitOpen(name) => format!("Provedor \"{name}\" em pausa após falhas seguidas."),
        }
    }
}

#[derive(Debug)]
struct BreakerState {
    failures: u32,
    open_until: Option<Instant>,
}

/// Circuit breaker. Barato de clonar: o estado é compartilhado.
#[derive(Debug, Clone)]
pub struct CircuitBreaker {
    name: Arc<str>,
    threshold: u32,
    cooldown: Duration,
    state: Arc<Mutex<BreakerState>>,
}

impl CircuitBreaker {
    pub fn new(name: &str) -> Self {
        Self::with_limits(name, 3, Duration::from_secs(60))
    }

    pub fn with_limits(name: &str, threshold: u32, cooldown: Duration) -> Self {
        Self {
            name: name.into(),
            threshold,
            cooldown,
            state: Arc::new(Mutex::new(BreakerState {
                failures: 0,
                open_until: None,
            })),
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn is_open(&self) -> bool {
        let state = self.state.lock().expect("estado do circuito");
        state.open_until.is_some_and(|until| Instant::now() < until)
    }

    pub fn success(&self) {
        self.state.lock().expect("estado do circuito").failures = 0;
    }

    pub fn failure(&self) {
        let mut state = self.state.lock().expect("estado do circuito");
        state.failures += 1;
        if state.failures >= self.threshold {
            state.open_until = Some(Instant::now() + self.cooldown);
            state.failures = 0;
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Policy {
    pub timeout: Duration,
    pub retries: u32,
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(8),
            retries: 1,
        }
    }
}

/// Executa `call` com tempo limite e nova tentativa. Uma chamada inteira (com
/// as novas tentativas) conta como uma falha só para o circuit breaker.
pub async fn with_policy<T, D, F, Fut>(
    breaker: &CircuitBreaker,
    policy: Policy,
    mut call: F,
) -> Result<T, CallError<D>>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<T, Attempt<D>>>,
{
    if breaker.is_open() {
        return Err(CallError::CircuitOpen(breaker.name().to_owned()));
    }
    let mut last = String::from("sem tentativas");
    for _ in 0..=policy.retries {
        match tokio::time::timeout(policy.timeout, call()).await {
            Ok(Ok(value)) => {
                breaker.success();
                return Ok(value);
            }
            Ok(Err(Attempt::Definitive(d))) => {
                breaker.success();
                return Err(CallError::Definitive(d));
            }
            Ok(Err(Attempt::Failed(message))) => last = message,
            Err(_) => last = format!("tempo esgotado ({} s)", policy.timeout.as_secs_f32()),
        }
    }
    breaker.failure();
    Err(CallError::Failed(last))
}

/// Fila global: garante um intervalo mínimo entre o início das chamadas (o
/// Nominatim público aceita no máximo 1 requisição por segundo).
#[derive(Debug)]
pub struct RateQueue {
    gap: Duration,
    last_start: AsyncMutex<Option<Instant>>,
}

impl RateQueue {
    pub fn new(gap: Duration) -> Self {
        Self {
            gap,
            last_start: AsyncMutex::new(None),
        }
    }

    /// Espera a vez e roda `call`. A próxima chamada espera só o INÍCIO desta,
    /// não o fim.
    pub async fn run<T, Fut: Future<Output = T>>(&self, call: impl FnOnce() -> Fut) -> T {
        {
            let mut last = self.last_start.lock().await;
            if let Some(previous) = *last {
                let ready = previous + self.gap;
                if Instant::now() < ready {
                    tokio::time::sleep_until(ready).await;
                }
            }
            *last = Some(Instant::now());
        }
        call().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    fn counter() -> Arc<AtomicU32> {
        Arc::new(AtomicU32::new(0))
    }

    #[tokio::test]
    async fn sucesso_na_segunda_tentativa() {
        let breaker = CircuitBreaker::new("t");
        let calls = counter();
        let c = calls.clone();
        let result: Result<u32, CallError<()>> = with_policy(&breaker, Policy::default(), || {
            let n = c.fetch_add(1, Ordering::SeqCst);
            async move {
                if n == 0 {
                    Err(Attempt::Failed("rede".into()))
                } else {
                    Ok(7)
                }
            }
        })
        .await;
        assert_eq!(result, Ok(7));
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        assert!(!breaker.is_open());
    }

    #[tokio::test]
    async fn resposta_definitiva_nao_tem_nova_tentativa_nem_abre_o_circuito() {
        let breaker = CircuitBreaker::with_limits("t", 1, Duration::from_secs(60));
        let calls = counter();
        let c = calls.clone();
        let result: Result<(), CallError<&str>> = with_policy(&breaker, Policy::default(), || {
            c.fetch_add(1, Ordering::SeqCst);
            async { Err(Attempt::Definitive("sem rota")) }
        })
        .await;
        assert_eq!(result, Err(CallError::Definitive("sem rota")));
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert!(!breaker.is_open());
    }

    #[tokio::test(start_paused = true)]
    async fn tres_falhas_seguidas_abrem_o_circuito_por_60_s() {
        let breaker = CircuitBreaker::new("t");
        for _ in 0..3 {
            let r: Result<(), CallError<()>> = with_policy(
                &breaker,
                Policy {
                    timeout: Duration::from_secs(1),
                    retries: 0,
                },
                || async { Err(Attempt::Failed("x".into())) },
            )
            .await;
            assert!(matches!(r, Err(CallError::Failed(_))));
        }
        assert!(breaker.is_open());
        let r: Result<(), CallError<()>> =
            with_policy(&breaker, Policy::default(), || async { Ok(()) }).await;
        assert_eq!(r, Err(CallError::CircuitOpen("t".into())));

        tokio::time::advance(Duration::from_secs(61)).await;
        assert!(!breaker.is_open());
        let r: Result<(), CallError<()>> =
            with_policy(&breaker, Policy::default(), || async { Ok(()) }).await;
        assert_eq!(r, Ok(()));
    }

    #[tokio::test(start_paused = true)]
    async fn tempo_esgotado_conta_como_falha() {
        let breaker = CircuitBreaker::new("t");
        let r: Result<(), CallError<()>> = with_policy(
            &breaker,
            Policy {
                timeout: Duration::from_secs(2),
                retries: 0,
            },
            || async {
                tokio::time::sleep(Duration::from_secs(10)).await;
                Ok(())
            },
        )
        .await;
        assert!(matches!(r, Err(CallError::Failed(m)) if m.contains("tempo esgotado")));
    }

    #[tokio::test(start_paused = true)]
    async fn fila_espaca_o_inicio_das_chamadas() {
        let queue = RateQueue::new(Duration::from_secs(1));
        let t0 = Instant::now();
        let mut starts = Vec::new();
        for _ in 0..3 {
            starts.push(queue.run(|| async { Instant::now() - t0 }).await);
        }
        assert_eq!(starts[0], Duration::ZERO);
        assert_eq!(starts[1], Duration::from_secs(1));
        assert_eq!(starts[2], Duration::from_secs(2));
    }
}
