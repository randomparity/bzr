use std::thread::spawn as start_thread;
use tokio::join as join_tasks;
use tokio::task::spawn as start_task;

pub fn threads() {
    // guard: std::thread::spawn
    drop(start_thread(|| {}));
    // guard: std::thread::Builder::spawn
    drop(std::thread::Builder::new().spawn(|| {}));
    // guard: std::thread::Builder::spawn_unchecked
    unsafe { drop(std::thread::Builder::new().spawn_unchecked(|| {})) };
    // guard: std::thread::scope
    std::thread::scope(|scope| {
        // guard: std::thread::Builder::spawn_scoped
        drop(std::thread::Builder::new().spawn_scoped(scope, || {}));
        // guard: std::thread::Scope::spawn
        drop(scope.spawn(|| {}));
    });
}

pub fn runtimes(
    handle: &tokio::runtime::Handle,
    runtime: &tokio::runtime::Runtime,
    local: &tokio::runtime::LocalRuntime,
) {
    // guard: tokio::runtime::Handle::spawn
    drop(handle.spawn(async {}));
    // guard: tokio::runtime::Handle::spawn_blocking
    drop(handle.spawn_blocking(|| {}));
    // guard: tokio::runtime::Runtime::spawn
    drop(runtime.spawn(async {}));
    // guard: tokio::runtime::Runtime::spawn_blocking
    drop(runtime.spawn_blocking(|| {}));
    // guard: tokio::runtime::LocalRuntime::spawn_local
    drop(local.spawn_local(async {}));
    // guard: tokio::runtime::LocalRuntime::spawn_blocking
    drop(local.spawn_blocking(|| {}));
}

pub fn tasks() {
    // guard: tokio::task::spawn
    drop(start_task(async {}));
    // guard: tokio::task::spawn_local
    drop(tokio::task::spawn_local(async {}));
    // guard: tokio::task::spawn_blocking
    drop(tokio::task::spawn_blocking(|| {}));
}

pub fn sets(
    // guard: tokio::task::JoinSet
    join: tokio::task::JoinSet<()>,
    // guard: tokio::task::LocalSet
    local: tokio::task::LocalSet,
) {
    drop((join, local));
}

pub async fn combinators() {
    // guard: tokio::join
    join_tasks!(async {}, async {});
    // guard: tokio::try_join
    drop(tokio::try_join!(async { Ok::<_, ()>(()) }, async {
        Ok::<_, ()>(())
    }));
    // guard: tokio::select
    tokio::select! { _ = async {} => {} }
}
