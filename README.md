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

将 `go env GOBIN` 指向的目录加入 `PATH`。如果该值为空，使用 `$(go env GOPATH)/bin`。固定版本时将 `@latest` 换成已发布的标签，例如 `@v0.2.0`。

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
~~~

[同包示例](tests/shared/wire.go) · [跨包注入](tests/cross/wire.go) · [接口绑定](tests/bind/wire.go) · [复合类型](tests/composite/wire.go) · [结构体注入](tests/struct/wire.go)

### 增量缓存

从 `v0.2.0` 起默认启用两级缓存。

~~~sh
# 查看本次复用和重新解析的包数
RS_WIRE_CACHE_STATS=1 rs-wire ./cmd/server

# 为单次运行指定缓存目录或禁用缓存
RS_WIRE_CACHE_DIR="$HOME/.cache/rs-wire-local" rs-wire ./cmd/server
RS_WIRE_CACHE_DIR=off rs-wire ./cmd/server

# 仅关闭包图缓存，继续复用解析索引
RS_WIRE_L2=off rs-wire ./cmd/server
~~~

- **L2 包图**按入口目录保存 `go list -deps -tags=wireinject` 的结果。每次用 `go env` 确认构建环境，检查模块和工作区配置、本地包的文件列表、构建约束、包名及导入。命中时显示 `metadata hit`，跳过 `go list`。常规函数体和构造函数改名通常只影响 L1。新增文件、改变导入或切换构建目标时会重新加载包图。文件头含块注释或原始字符串时，保守地比较整个文件。
- **L1 解析索引**按生成器二进制、包目录、导入路径和入口角色隔离。文件名、文件内容或直接导入的包名变化时，重新解析对应包。多个入口可共享依赖包索引。统计中的 `hits` 和 `misses` 仅指 L1。

每次运行仍会求解依赖并执行 `gofmt`。输出内容相同时保留 `wire_gen.go` 的修改时间。标准库和已下载的版本化模块按工具链和模块版本复用，直接修改这些目录后请禁用缓存重新生成。使用 vendor、`-overlay`、`-modfile` 或无法确定模块环境时回退到 `go list`。缓存首次建立和失效时会有额外扫描开销。

缓存保存在系统用户缓存下的 `rs-wire/index`，与启动器下载目录分开。macOS 使用 `~/Library/Caches`，Linux 使用 `$XDG_CACHE_HOME` 或 `~/.cache`，Windows 使用 `%LOCALAPPDATA%`。索引可能包含源码声明和表达式，请使用个人缓存目录。删除索引后会自动重建。缓存无法读写或反序列化时，生成器会重新解析源文件。

### 生成文件风格

从 `v0.1.2` 起，以 Google Wire v0.7.0 的输出为对照。生成文件沿用原版文件头、构建标签、导入分组、注入器注释和 `//go:generate` 指令。运行 `go generate` 仍会调用 Google Wire；要使用 Rust 生成器，请直接执行 `rs-wire`。

生成器还会保留匿名导入，复制注入文件里的普通函数、方法、类型、常量和变量。没有注入器时，命令成功退出并保留原文件。需要自定义文件头时运行 `rs-wire -header_file ./header.txt ./cmd/server`。

`v0.2.0` 通过了 [Google Wire v0.7.0 官方测试集](https://github.com/google/wire/tree/v0.7.0/internal/wire/testdata) 的 70 个案例。42 个正例的生成文件逐字节一致，另一个正例无需生成文件。43 个正例的运行输出一致，27 个反例均返回错误并保留已有文件。错误文案不要求逐字一致。

## 性能基准

### Google Wire v0.7.0 与 rs-wire v0.2.0

在两个匿名 Go 包上，每次先移除 `wire_gen.go`，再分别启动两款工具重新生成。**两边输出逐字节一致**。下表是每种场景 5 轮的中位数，括号内为耗时范围。

| 样本 | 工具及缓存状态 | 生成耗时（毫秒） | 峰值 RSS（MiB） |
| --- | --- | ---: | ---: |
| A · 3 个注入器 | Google Wire | 2,486.60（2,379.93–2,517.60） | 1,244.86 |
| A | rs-wire 空缓存 | 385.83（381.05–398.28） | 50.83 |
| A | rs-wire 热缓存 | **56.83**（56.66–57.22） | **12.23** |
| B · 1 个注入器 | Google Wire | 2,524.62（2,387.72–2,607.41） | 1,253.78 |
| B | rs-wire 空缓存 | 399.71（396.88–448.52） | 51.17 |
| B | rs-wire 热缓存 | **58.82**（56.78–63.51） | **12.38** |

这两个样本中，Google Wire 耗时是 rs-wire 空缓存的 **6.3–6.4 倍**，是热缓存的 **42.9–43.8 倍**。空缓存指使用新的 rs-wire 缓存目录，Go 和操作系统缓存均保留。热缓存命中后跳过 `go list` 和未修改包的源码解析，仍会求解依赖、格式化并写回缺失的文件。

### 从 v0.1.2 升级

另取 8 个包（含上面的 A、B），共 129 个注入器，保留上次生成文件。无改动重复生成时，各包耗时中位数之和从 **6.729 秒降至 0.928 秒**。下表单列其中一个含 49 个注入器的包，展示缓存失效的代价。

| 样本 H · 生成耗时中位数 | v0.1.2 | v0.2.0 |
| --- | ---: | ---: |
| 首次建立缓存 | 1,045.92 ms | 1,140.19 ms |
| 无改动重跑 | 1,045.10 ms | 152.64 ms |
| 修改构造函数名 | 1,062.17 ms | 161.49 ms |
| 增删 Go 文件 | 1,050.82 ms | 353.20 ms |

首次建立索引有额外开销。修改构造函数名后，样本 H 复用了包图和 53 个包的解析结果，仅重新解析 1 个包。增删 Go 文件时需再次运行 `go list`。旧版没有 rs-wire 缓存，表中第一行是同场对照。

### 测量方法

- Apple M1 Pro，8 核，16 GiB，macOS arm64，Go 1.24.6，Rust 1.101.0。使用原生 Release 二进制，设置 `GOMAXPROCS=2` 和 `GOMEMLIMIT=2560MiB`。
- 预热后串行测量，每个场景各 5 轮。计时从启动进程到生成结束，不含安装、下载、编译工具或运行包测试。约每 3 毫秒采样进程组 RSS，包含子进程。短时峰值可能被漏采，共享页可能重复计数。
- 样本源码未公开。不同项目的依赖图、缓存命中率和类型检查范围会影响耗时。建议在项目副本中比较输出并运行包测试。

[本次 150 条匿名测量记录](docs/benchmark-v0.2.0.csv) · [v0.1.0 历史数据](docs/benchmark.csv)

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
sh tests/style.sh
sh tests/cache.sh
sh tests/metadata.sh
sh tests/upstream.sh
sh tests/check.sh target/debug/rs-wire sideeffect
sh tests/check.sh "$(command -v wire)"
sh tests/check.sh
sh tests/check.sh "$(command -v wire)" cross
sh tests/check.sh target/debug/rs-wire cross
sh tests/check.sh "$(command -v wire)" bind
sh tests/check.sh target/debug/rs-wire bind
sh tests/check.sh "$(command -v wire)" composite
sh tests/check.sh target/debug/rs-wire composite
sh tests/check.sh "$(command -v wire)" struct
sh tests/check.sh target/debug/rs-wire struct
sh tests/bind-errors.sh "$(command -v wire)"
sh tests/bind-errors.sh
sh tests/errors.sh
~~~

`tests/upstream.sh` 从 Go 模块缓存读取 Google Wire v0.7.0 官方测试集。43 个正例核对生成文件和程序输出（含一个不产生文件的案例），27 个反例检查错误退出和原文件保留，不要求诊断文案相同。`sideeffect` 另行验证匿名导入触发的注册逻辑。

`tests/style.sh` 在六组样本中逐字节比较两款工具独立生成的 `wire_gen.go`。五组生成对照命令分别使用原版 Wire 和 rs-wire 运行同包、跨包、接口绑定、复合类型和结构体注入测试。跨包样本包含两个同名 client 包、嵌套集合、共享依赖和失败回滚。绑定错误脚本检查错误绑定是否被拒绝、失败时原文件是否保留。最后一条检查缺失依赖、重复注册、循环依赖、数组长度不匹配和不支持的常量表达式，并核对失败时原文件保持不变。

## 发布流程

[GitHub Actions](https://github.com/MZmiao/rs-wire/actions/workflows/release.yml) 在拉取请求中验证启动器和生成器。推送到 `main` 后还会按平台构建原生程序，供维护者检查。

发布前，确保 `Cargo.toml` 与 `Cargo.lock` 中的项目版本一致，并确认目标提交的构建通过。推送对应的正式版本标签（`v主版本.次版本.修订号`）后，工作流核对版本，重新测试并构建五个平台。所有构建成功后，发布任务将可执行文件和 `SHA256SUMS` 一起上传到 GitHub Releases。
