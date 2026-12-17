//! `ComputePool` sobre o Tokio: a simulação roda em `spawn_blocking`, limitada por um
//! semáforo com 1 permissão por vCPU. Assim os workers async (2 no box de 2 vCPU) nunca
//! ficam presos em CPU e `/healthz` continua respondendo; o excesso espera na fila do
//! semáforo em vez de disputar timeslice em centenas de threads bloqueantes.

use application::ports::{BoxFuture, ComputePool, CpuJob, PortResult};
use domain::DomainError;
use domain::simulation::SimulationResult;
use std::sync::Arc;
use tokio::sync::Semaphore;

pub struct TokioComputePool {
    permits: Arc<Semaphore>,
}

impl TokioComputePool {
    pub fn new(parallelism: usize) -> Self {
        Self {
            permits: Arc::new(Semaphore::new(parallelism.max(1))),
        }
    }

    pub fn per_cpu() -> Self {
        Self::new(
            std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(2),
        )
    }
}

impl ComputePool for TokioComputePool {
    fn run(&self, job: CpuJob) -> BoxFuture<'static, PortResult<SimulationResult>> {
        let permits = self.permits.clone();
        Box::pin(async move {
            let _permit = permits
                .acquire_owned()
                .await
                .map_err(|_| DomainError::upstream("compute pool closed"))?;
            tokio::task::spawn_blocking(job)
                .await
                .map_err(|e| DomainError::upstream(format!("compute job failed: {e}")))
        })
    }
}
