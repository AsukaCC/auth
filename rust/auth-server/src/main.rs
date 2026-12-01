mod accounts;
mod http;
use anyhow::{Context, Result, bail};
use auth_core::{Bootstrap, Store};
use std::{env, net::SocketAddr, path::Path};
use zeroize::Zeroizing;

#[tokio::main]
async fn main() -> Result<()> {
    match dotenvy::from_filename(".env") {
        Ok(_) => (),
        Err(dotenvy::Error::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => (),
        Err(_) => bail!("无法读取 .env，请检查文件格式与权限"),
    }
    let args: Vec<_> = env::args_os().skip(1).collect();
    let packaged = match args.as_slice() {
        [] => false,
        [flag] if flag == "--serve" => true,
        _ => bail!("用法：auth-server [--serve]"),
    };
    let dir = if packaged {
        env::var_os("AUTH_DATA_DIR").context("服务模式须指定 AUTH_DATA_DIR")?
    } else {
        env::var_os("AUTH_RUST_DEV_DATA_DIR")
            .context("开发版须指定独立的 AUTH_RUST_DEV_DATA_DIR")?
    };
    anyhow::ensure!(!dir.is_empty(), "数据目录不能为空");
    let addr: SocketAddr = env::var("AUTH_ADDR")
        .unwrap_or_else(|_| "127.0.0.1:8080".into())
        .parse()?;
    anyhow::ensure!(packaged || addr.ip().is_loopback(), "开发版仅允许本机监听");
    let store = Store::open(
        Path::new(&dir),
        Bootstrap {
            email: &env::var("AUTH_ADMIN_EMAIL").unwrap_or_default(),
            name: &env::var("AUTH_ADMIN_NAME").unwrap_or_default(),
            password: &Zeroizing::new(env::var("AUTH_ADMIN_PASSWORD").unwrap_or_default()),
        },
    )?;
    let app = http::router(
        store,
        &env::var("AUTH_PUBLIC_URL").unwrap_or_else(|_| "http://127.0.0.1:5173".into()),
        env::var("AUTH_SECURE_COOKIE").as_deref() == Ok("true"),
    )?;
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async {
        let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("无法监听 SIGTERM");
        tokio::select! {_ = tokio::signal::ctrl_c()=>(), _ = term.recv()=>()}
    })
    .await?;
    Ok(())
}
