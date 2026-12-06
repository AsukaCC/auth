use anyhow::{Result, bail};
use std::{env, path::Path};
mod image_archive;
mod migration;
mod package;
mod rollback;
mod switch;

fn main() -> Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    match args.as_slice() {
        [cmd, root] if cmd == "release" => package::build(Path::new(root))?,
        [cmd, root] if cmd == "install" => migration::fresh(Path::new(root))?,
        [cmd, root, version, arch, server, agent] if cmd == "package" => {
            let text = |s: &std::ffi::OsString| {
                s.clone()
                    .into_string()
                    .map_err(|_| anyhow::anyhow!("参数必须为 UTF-8"))
            };
            package::create(
                Path::new(root),
                &text(version)?,
                &text(arch)?,
                &text(server)?,
                &text(agent)?,
            )?;
        }
        [cmd, directory] if cmd == "check-migration" => {
            let from = auth_core::rehearse(Path::new(directory))?;
            println!(
                "迁移演练通过：结构 {from} → {}；原库未升级。",
                auth_core::SCHEMA_VERSION
            );
        }
        [cmd, directory, destination] if cmd == "stage-copy" => {
            let from = auth_core::stage_copy(Path::new(directory), Path::new(destination))?;
            println!(
                "已生成结构 {from} → {} 的独立测试副本（含原始凭据，须安全保管）。原目录未升级。",
                auth_core::SCHEMA_VERSION
            );
        }
        [cmd, directory] if cmd == "inspect-rollback" => {
            match rollback::inspect(Path::new(directory))? {
                Some(id) => println!("兼容的上一 Rust 镜像：{id}（仅检查，未切换）"),
                None => println!("没有可回退的兼容 Rust 镜像。"),
            }
        }
        [cmd, root, volume] if cmd == "migrate-stopped" => {
            migration::run(Path::new(root), Path::new(volume), false)?;
            println!("结构 4 数据已就绪，原备份已保留。此命令未启动服务；禁止启动 Go 镜像。");
        }
        [cmd, root, volume] if cmd == "upgrade-go" => {
            migration::run(Path::new(root), Path::new(volume), true)?;
            println!("Rust 认证服务已健康，未登记任何 Go 回退镜像。");
        }
        [cmd, root] if cmd == "rollback" || cmd == "recover-switch" => {
            switch::run(Path::new(root), cmd == "recover-switch")?;
        }
        [cmd, root, version] if cmd == "update" => switch::update(
            Path::new(root),
            Some(
                version
                    .to_str()
                    .ok_or_else(|| anyhow::anyhow!("版本无效"))?,
            ),
        )?,
        [cmd, root] if cmd == "recover-update" => switch::update(Path::new(root), None)?,
        _ => bail!(
            "用法：authctl check-migration <数据目录> | stage-copy <数据目录> <新副本目录> | inspect-rollback <安装目录> | migrate-stopped <完整安装目录> <已停服数据卷的本机挂载目录> | rollback <安装目录> | recover-switch <安装目录>"
        ),
    }
    Ok(())
}
