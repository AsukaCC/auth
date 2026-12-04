# Rust 迁移与验证

2.0 的 Compose 和离线包使用 Rust；1.x 安装需要使用完整包在宿主机进行一次单向升级。

| 组件 | 实现与边界 |
| --- | --- |
| Web | 保留 React、TypeScript、Vite。Rust 服务提供生产静态资源，浏览器仍使用原 API。 |
| 认证服务 | `rust/auth-server`：Axum 路由、SQLite 工作线程、控制台 Cookie、第三方 Bearer 会话和 API Key；密码、2FA、OAuth、恢复和审计在服务端校验。 |
| 存储 | `rust/auth-core`：SQLite、目录锁、主密钥、旧凭据兼容、备份与迁移。旧库不能由服务启动过程自动升级。 |
| 宿主机工具 | `rust/authctl`：副本演练、停服数据迁移、同结构 Rust 镜像回退和中断切换恢复。停服数据迁移不启动新服务，也不等于升级发布成功。 |
| 部署控制 | `rust/deploy-agent` 通过私有 Unix socket 提供 `/v2`，持久化幂等任务并检查发布清单。只有代理可访问 Docker；管理 API 不向它转发登录 Cookie、密码或 2FA 码。 |

## 升级边界

目标结构是 **4**。已知 Go 结构 0、1、2、3 均可直接演练迁移；保留已有数据、主密钥、密码摘要和会话。未知结构、缺失密钥、密文无法验证或拿不到数据目录独占锁时拒绝操作。

迁移前复制并校验停服数据，在另一个副本演练；随后才写 `.deployment/rust-cutover`、`schema-floor` 并在原库提交事务。进入该边界后禁止再启动 Go，也不自动恢复旧数据库。重试同一镜像不会替换首次备份。替代中断目标须使用更高版本、相同结构的 Rust 镜像。

正常 Rust 回退只接受发布记录中已验证的同结构 Rust 镜像 ID。流程停服备份、保留当前数据卷、验证新容器的镜像与健康状态，最后提交部署记录。`recover-switch` 仅重试中断的 Rust 切换，不执行 Go 恢复脚本。

## 验证

源码 Compose 部署也可以在「系统更新」检查正式发布。当前镜像标为 `dev` 时，页面显示发布版本和安装包信息；在线切换需要已托管且版本可比较的部署。公共仓库通过 GitHub 最新正式发布页定位固定标签，再验证对应平台的清单和安装包大小。配置 Token 文件的仓库通过 GitHub API 查询。

在仓库根目录运行（仅使用临时数据库和独立 Compose 项目）：

```sh
make test-rust
docker build --provenance=false --build-arg VERSION=2.0.0-dev.2 \
  --target server -t auth-center-rust-test:2.0.0-dev.2 .
python3 scripts/test_rust_container.py auth-center-rust-test:2.0.0-dev.2 target/debug/authctl
```

测试覆盖旧凭据、OAuth 回调 state 和重放、管理员部署操作二次验证、容器健康、静态首页、容器重建以及同结构回退后的会话持久化。容器切换测试使用不同版本标签的同一程序，验证部署行为，不替代不同 Rust 发行版之间的业务兼容测试。

`scripts/test_rust_legacy.py` 可从历史 amd64 离线包生成真实 Go 数据，用 `stage-copy` 验证副本迁移，不升级或覆盖源目录。所有副本和备份都含凭据，应与原数据同等保护。

## Linux 宿主机升级

1. 先保留一份独立、验证过的停服备份，包括整卷、`.env` 和 `.deployment/`。核实磁盘空间。使用对应 CPU 架构的可信完整包覆盖原安装目录的发行文件，保留配置、数据卷与发布记录。不要使用 `down -v`。
2. 等待旧版部署任务结束，停掉旧部署代理（如存在），保留 Auth 容器及其命名卷。检查没有旧版 `pending` 或运行中的发布操作。不要删除数据目录锁。
3. 在安装目录执行以下命令，自定义项目须填写原项目名。卷挂载点必须属于同一台 Linux Docker 主机，不能填备份目录、远程 Docker 路径或 Docker Desktop 虚拟机外的同名路径。

```sh
PROJECT=auth-center
VOLUME_DIR=$(docker volume inspect --format '{{.Mountpoint}}' "${PROJECT}_auth-data")
sudo env AUTH_PROJECT_NAME="$PROJECT" ./authctl upgrade-go . "$VOLUME_DIR"
```

4. 确认两个服务健康，以原账户登录，确认没有 Go 回退候选。保留首次备份。中断时先核对 `.deployment/rust-apply` 与 `rust-cutover`，重试原完整包或使用兼容的更高 Rust 修复版本。旧 `authctl.sh` 不再是管理入口。

全新安装使用 `./authctl install .`，后续已管理的 Rust 部署可使用网页或 `./authctl update . <版本>`。同结构 Rust 回退使用 `./authctl rollback .`；中断任务按记录使用 `recover-update` 或 `recover-switch`。如果留下 `operation.lock`，先确认宿主机和代理没有发布任务在运行，再清除空的发布锁目录。不要删除整个发布状态目录。
