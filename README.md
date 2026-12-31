<h1 align="center">rs-wire</h1>

<p align="center">用 Rust 编写的 Go 依赖注入代码生成器，支持常用的 Google Wire 声明。</p>

<p align="center">
  <a href="#安装">安装</a> · <a href="#使用">使用</a> · <a href="#性能基准">性能基准</a> · <a href="#兼容范围">兼容范围</a> · <a href="#验证">验证</a>
</p>

## 安装

运行时需要 Go SDK。确保 `go` 和 `gofmt` 在 `PATH` 中。

### 通过 Go 安装

使用 Go 1.22 或更新版本安装[正式版本](https://github.com/MZmiao/rs-wire/releases)的启动器：

~~~sh
go install github.com/MZmiao/rs-wire/cmd/rs-wire@latest
rs-wire --version
rs-wire --help
~~~

将 `go env GOBIN` 指向的目录加入 `PATH`。如果该值为空，使用 `$(go env GOPATH)/bin`。固定版本时将 `@latest` 换成已发布的标签，例如 `@v0.3.1`。

`--version` 离线显示启动器对应的版本。首次运行 `--help` 或生成代码时，启动器从 GitHub Releases 下载同版本的原生程序，按 `SHA256SUMS` 校验后存入系统用户缓存目录下的 `rs-wire/<版本>/`。再次运行直接使用缓存。生成代码时，Go 仍需能解析项目依赖。

| 系统 | 预构建目标 |
| --- | --- |
| Linux（GNU） | amd64、arm64 |
| macOS | Intel、Apple Silicon |
| Windows | amd64 |

### 通过 Cargo 安装

使用 Rust stable、Cargo 和 C 编译器直接构建原生程序。选择此方式时无需 Go 启动器。

~~~sh
cargo install --locked --git https://github.com/MZmiao/rs-wire.git rs-wire
rs-wire --version
~~~

## 使用

在已有 [Google Wire](https://github.com/google/wire) 声明的 Go 项目中运行。保留项目对 `github.com/google/wire` 的依赖，生成时无需安装 `wire` 命令。

> [!IMPORTANT]
> 生成内容有变化时，rs-wire 会覆盖目标包的 `wire_gen.go`。首次试用前先保存现有文件，生成后检查差异并运行包测试。

~~~sh
# 在包含注入器的目录中
rs-wire
go test .

# 或从模块根目录指定单个包
rs-wire ./cmd/server
go test ./cmd/server

# 从 v0.3.1 起支持多个包、Go 导入路径和递归模式
rs-wire ./cmd/... ./internal/... ./pkg/...
rs-wire gen -header_file ./header.txt ./cmd/... ./internal/...
~~~

多包模式通过 `go list -tags=wireinject` 展开，按目录串行生成，重叠模式只处理一次。没有注入器的包会跳过。模式加载出错时终止；单包生成失败时保留该包原文件，继续处理其余包并最终返回非零状态。

[同包示例](tests/shared/wire.go) · [跨包注入](tests/cross/wire.go) · [接口绑定](tests/bind/wire.go) · [复合类型](tests/composite/wire.go) · [结构体注入](tests/struct/wire.go)

### 增量缓存

从 `v0.3.0` 起默认启用三级缓存。L3 按入口缓存最近一次成功生成并格式化的 `wire_gen.go`。

~~~sh
# 查看本次复用和重新解析的包数
RS_WIRE_CACHE_STATS=1 rs-wire ./cmd/server

# 为单次运行指定缓存目录或禁用缓存
RS_WIRE_CACHE_DIR="$HOME/.cache/rs-wire-local" rs-wire ./cmd/server
RS_WIRE_CACHE_DIR=off rs-wire ./cmd/server

# 关闭结果缓存，保留 L1 和 L2
RS_WIRE_L3=off rs-wire ./cmd/server

# 关闭包图和结果缓存，继续复用解析索引
RS_WIRE_L2=off rs-wire ./cmd/server
~~~

- **L2 包图**按入口目录保存 `go list -deps -tags=wireinject` 的结果。每次用 `go env` 确认构建环境，检查模块和工作区配置、本地包的文件列表、构建约束、包名及导入。命中时显示 `metadata hit`，跳过 `go list`。修改普通函数体或构造函数名通常可以复用包图，但会使对应的 L1 索引和 L3 结果失效。新增文件、改变导入或切换构建目标时会重新加载包图。文件头含块注释或原始字符串时，保守地比较整个文件。
- **L1 解析索引**按生成器二进制、包目录、导入路径和入口角色隔离。文件名、文件内容或直接导入的包名变化时，重新解析对应包。多个入口可共享依赖包索引。统计中的 `hits` 和 `misses` 仅指 L1。
- **L3 生成结果**在 L2 检查环境和包图时，同步计算本地依赖目录内非测试 Go 源文件的内容指纹。匹配文件头内容以及 `gofmt` 的路径、大小和修改时间后，直接复用已格式化的输出。命中时统计显示 `result hit`，跳过 L1、依赖求解和 `gofmt`。即使只改了普通函数体，L3 也会保守地失效。带有 `!wireinject` 构建约束的常规生成文件不参与输入指纹，因此删除后仍可恢复。

输出内容相同时保留 `wire_gen.go` 的修改时间。标准库和已下载的版本化模块按工具链和模块版本复用，直接修改这些目录后请禁用缓存重新生成。使用 vendor、`-overlay`、`-modfile` 或无法确定模块环境时回退到 `go list`。缓存首次建立和失效时会有额外扫描开销。

缓存保存在系统用户缓存下的 `rs-wire/index`，与启动器下载目录分开。macOS 使用 `~/Library/Caches`，Linux 使用 `$XDG_CACHE_HOME` 或 `~/.cache`，Windows 使用 `%LOCALAPPDATA%`。缓存可能包含源码声明、表达式和完整生成文件，请使用个人缓存目录。删除索引后会自动重建。缓存不可用时，生成器会回退到可用的缓存层或重新生成。

### 生成文件风格

从 `v0.1.2` 起，以 Google Wire v0.7.0 的输出为对照。生成文件沿用原版文件头、构建标签、导入分组、注入器注释和 `//go:generate` 指令。运行 `go generate` 仍会调用 Google Wire；要使用 Rust 生成器，请直接执行 `rs-wire`。

生成器还会保留匿名导入，复制注入文件里的普通函数、方法、类型、常量和变量。没有注入器时，命令成功退出并保留原文件。需要自定义文件头时运行 `rs-wire -header_file ./header.txt ./cmd/server`。

`v0.3.1` 通过了 [Google Wire v0.7.0 官方测试集](https://github.com/google/wire/tree/v0.7.0/internal/wire/testdata) 的 70 个案例。42 个正例的生成文件逐字节一致，另一个正例无需生成文件。43 个正例的运行输出一致，27 个反例均返回错误并保留已有文件。错误文案不要求逐字一致。

## 性能基准

### Google Wire v0.7.0 与 rs-wire v0.3.0

每轮先移除 `wire_gen.go`，再分别运行两款工具。两个匿名样本中，Google Wire 完整生成的耗时是 rs-wire **空缓存生成的 6.5–6.8 倍**，是 **L3 缓存恢复的 57.8–58.7 倍**。每轮都核对了输出文件，结果逐字节一致。

| 样本 | 工具与场景 | 耗时中位数（毫秒） | 五轮范围（毫秒） | 峰值 RSS 中位数（MiB） |
| --- | --- | ---: | ---: | ---: |
| A · 3 个注入器 | Google Wire 完整生成 | 2,825.20 | 2,710.43–2,876.33 | 1,167.67 |
| A | rs-wire 空缓存生成 | 418.10 | 412.13–434.43 | 50.28 |
| A | rs-wire L3 恢复 | **48.12** | 46.28–57.84 | **9.84** |
| B · 1 个注入器 | Google Wire 完整生成 | 2,762.92 | 2,672.41–2,788.05 | 1,225.92 |
| B | rs-wire 空缓存生成 | 426.25 | 423.49–444.89 | 51.08 |
| B | rs-wire L3 恢复 | **47.80** | 47.27–50.75 | **9.05** |

空缓存使用新的 rs-wire 缓存目录，保留 Go 和操作系统缓存。L3 命中时校验输入并写回已格式化的结果，跳过依赖求解和 `gofmt`。评估首次使用时请看空缓存数据。

### 从 v0.2.0 升级

在 8 个包、129 个注入器上，无改动重跑时，各包耗时中位数之和从 **994.80 ms 降到 626.52 ms**，减少 **37.0%**。删除输出文件后再运行，从 1,001.57 ms 降到 636.34 ms，减少 36.5%。

下表展示其中一个含 49 个注入器的包。修改源码后 L3 失效，重建结果会增加少量开销。

| 样本 H · 耗时中位数 | v0.2.0 | v0.3.0 |
| --- | ---: | ---: |
| 无改动重跑 | 162.78 ms | **87.47 ms** |
| 删除生成文件后恢复 | 162.39 ms | **93.27 ms** |
| 空缓存生成 | 1,227.66 ms | 1,247.18 ms |
| 修改构造函数名 | 171.58 ms | 177.48 ms |
| 增删 Go 文件 | 395.34 ms | 407.24 ms |

### 测量方法

- Apple M1 Pro，8 核，16 GiB，macOS arm64，Go 1.24.6，Rust 1.101.0。使用原生 Release 二进制，设置 `GOMAXPROCS=2` 和 `GOMEMLIMIT=2560MiB`。
- 预热后串行测量，每个场景各 5 轮。计时从启动进程到生成结束，不含安装、下载、编译工具或运行包测试。约每 3 毫秒采样进程组 RSS，包含子进程。短时峰值可能被漏采，共享页可能重复计数。
- 样本源码未公开。不同项目的依赖图、缓存命中率和类型检查范围会影响耗时。建议在项目副本中比较输出并运行包测试。

[本次 230 条匿名测量记录](docs/benchmark-v0.3.0.csv) · [v0.2.0 历史数据](docs/benchmark-v0.2.0.csv) · [v0.1.0 历史数据](docs/benchmark.csv)

## 兼容范围

支持同包普通函数、跨包导出函数、命名类型、指针、Map、切片和定长数组、注入器参数、嵌套 `wire.NewSet`、多个入口，以及构造函数返回的 `func()` 和 `error`。每次注入按类型复用实例，失败时逆序释放已创建的资源。

跨包类型按完整导入路径、类型名和指针层数匹配。同一个包在不同文件里可以有不同别名。两个导入包同名时，生成器会给后一个包的别名追加数字。仅用于组织集合的包不会出现在生成文件的导入列表里。

### 复合类型

构造函数和注入器的参数、返回值可以嵌套组合，例如 `map[string]client.Conn`、`map[keys.Key][]*model.Client` 和 `*[2][]*model.Client`。Map 键和值分别按声明包解析，导入别名不影响类型匹配。

数组长度支持整数文字和直接赋整数值的包级常量。例如 `const Width = 2` 时，`[Width]int` 和 `[2]int` 匹配，`[3]int` 是另一种类型。暂不计算 `iota` 和 `[1+1]int` 等常量表达式。支持空结构体 `struct{}` 和可变参数 `...T`。通道、带字段的匿名结构体和一般函数类型尚未支持。

### 接口绑定

在注入入口或嵌套的 `wire.NewSet` 中使用 `wire.Bind(new(Reader), new(*Client))`。值类型用 `new(Client)`。绑定所在集合必须提供对应的具体类型，入口也可以使用注入器参数。接口和具体类型共用同一实例，清理函数只执行一次。

生成器检查命名接口、方法签名、指针和值接收者，以及常见的嵌入方法。复杂的嵌入歧义、类型别名等仍需由 Go 编译器验证。

### 结构体注入

从 `v0.1.1` 起，可在 `wire.Build` 或 `wire.NewSet` 中使用 `wire.Struct`。

~~~go
wire.Struct(new(Config), "*")           // 注入全部可用字段
wire.Struct(new(Config), "Host", "Port") // 只注入列出的字段
~~~

同一个声明可提供 `Config` 和 `*Config`。全字段注入跳过带 `wire:"-"` 标签的字段。按名选择时，未选字段保留零值。跨包注入只能选择导出字段。所选字段的类型必须互不相同，依赖的实例和清理函数由当前注入器复用。

### 值注入与字段提取

~~~go
wire.Value("localhost")
wire.InterfaceValue(new(io.Reader), strings.NewReader("hello"))
wire.FieldsOf(new(*Config), "Host", "Port")
~~~

- `wire.Value` 支持常见字面量、包级变量、命名类型转换、结构体字面量及其指针。生成器会把表达式写入包级变量，在包初始化时求值。接口类型使用 `wire.InterfaceValue`。
- `wire.FieldsOf(new(Config), "Host")` 提供字段值。使用 `new(*Config)` 时还可以提供该字段的地址。父结构体必须来自注入器参数或其他 Provider。
- 注入函数体应只包含一次 `wire.Build(...)` 或 `panic(wire.Build(...))`，后面可以有一条 `return`。非法声明会在写入文件前报错。

### 其他限制

当前版本按语法和已加载的声明推导类型，不能代替完整的 Go 类型检查。泛型、类型别名、复杂表达式和嵌套变量遮蔽仍可能与原版有差异。生成后请运行目标包的测试。

## 验证

以下脚本在临时目录中运行。原版对照需要 Google Wire v0.7.0，错误用例需要 ripgrep。

~~~sh
go test -p=2 ./cmd/rs-wire
cargo build --locked
# 如果 wire 已是 rs-wire 的软链接，请将 WIRE_BIN 指向原版 Wire
export WIRE_BIN="${WIRE_BIN:-$(command -v wire)}"
sh tests/style.sh
sh tests/multi.sh
sh tests/cache.sh
sh tests/metadata.sh
sh tests/result.sh
sh tests/upstream.sh
sh tests/check.sh target/debug/rs-wire sideeffect
sh tests/check.sh "$WIRE_BIN"
sh tests/check.sh
sh tests/check.sh "$WIRE_BIN" cross
sh tests/check.sh target/debug/rs-wire cross
sh tests/check.sh "$WIRE_BIN" bind
sh tests/check.sh target/debug/rs-wire bind
sh tests/check.sh "$WIRE_BIN" composite
sh tests/check.sh target/debug/rs-wire composite
sh tests/check.sh "$WIRE_BIN" struct
sh tests/check.sh target/debug/rs-wire struct
sh tests/bind-errors.sh "$WIRE_BIN"
sh tests/bind-errors.sh
sh tests/errors.sh
~~~

`tests/upstream.sh` 从 Go 模块缓存读取 Google Wire v0.7.0 官方测试集。43 个正例核对生成文件和程序输出（含一个不产生文件的案例），27 个反例检查错误退出和原文件保留，不要求诊断文案相同。`sideeffect` 另行验证匿名导入触发的注册逻辑。

`tests/style.sh` 在六组样本中逐字节比较两款工具独立生成的 `wire_gen.go`。五组生成对照命令分别使用原版 Wire 和 rs-wire 运行同包、跨包、接口绑定、复合类型和结构体注入测试。跨包样本包含两个同名 client 包、嵌套集合、共享依赖和失败回滚。绑定错误脚本检查错误绑定是否被拒绝、失败时原文件是否保留。最后一条检查缺失依赖、重复注册、循环依赖、数组长度不匹配和不支持的常量表达式，并核对失败时原文件保持不变。

## 发布流程

[GitHub Actions](https://github.com/MZmiao/rs-wire/actions/workflows/release.yml) 在拉取请求中验证启动器和生成器。推送到 `main` 后还会按平台构建原生程序，供维护者检查。

发布前，确保 `Cargo.toml` 与 `Cargo.lock` 中的项目版本一致，并确认目标提交的构建通过。推送对应的正式版本标签（`v主版本.次版本.修订号`）后，工作流核对版本，重新测试并构建五个平台。所有构建成功后，发布任务将可执行文件和 `SHA256SUMS` 一起上传到 GitHub Releases。
