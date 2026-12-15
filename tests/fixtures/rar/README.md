# RAR 只读测试夹具（M4）

所有归档均为真实 RAR 格式（非 ZIP 改名），固定内容一致：
`hello.txt`、`dir/note.txt`（归档内存 `dir\note.txt`）、`binary.bin`、`empty.txt`。

## 文件与生成方式

| 文件 | 格式 / 特性 | 生成方式 |
|:--|:--|:--|
| `rar4.rar` | RAR4（marker `52 61 72 21 1A 07 00`），**stored** | 见下方说明 |
| `rar5.rar` | RAR5，普通非固实压缩 | WinRAR 7.11 `Rar.exe` `-m5` |
| `solid.rar` | RAR5，固实（solid） | WinRAR 7.11 `Rar.exe` `-m5 -s` |
| `encrypted.rar` | RAR5，文件内容 + **文件头**加密（`-hp`） | WinRAR 7.11 `Rar.exe` `-m5 -hparchivekit-rar-pass` |
| `encrypted-content.rar` | RAR5，**仅内容加密**（`-p`，文件头明文） | WinRAR 7.11 `Rar.exe` `-m5 -parchivekit-rar-pass` |

`encrypted.rar` / `encrypted-content.rar` 的已知密码：`archivekit-rar-pass`。

`encrypted-content.rar` 用于覆盖“头可列、提取时才要密码”的路径：无密码 `list` 可成功，
`extract` 返回 `PasswordRequired`，错密码返回 `WrongPassword`，正确密码提取成功。

`rar5.rar` / `solid.rar` / `encrypted.rar` / `encrypted-content.rar` 的生成命令（在内容目录下执行）：

```powershell
& 'C:\Program Files\WinRAR\Rar.exe' a -r -ep1 -m5 -y rar5.rar *
& 'C:\Program Files\WinRAR\Rar.exe' a -r -ep1 -m5 -s -y solid.rar *
& 'C:\Program Files\WinRAR\Rar.exe' a -r -ep1 -m5 -hparchivekit-rar-pass -y encrypted.rar *
& 'C:\Program Files\WinRAR\Rar.exe' a -r -ep1 -m5 -parchivekit-rar-pass -y encrypted-content.rar *
```

### 关于 `rar4.rar`

本机 WinRAR 7.11 已移除 RAR4 写入能力（`Rar.exe a -ma4 ...` 返回
`未知选项: ma4`；`WhatsNew.txt` 明确写“不再支持以 RAR 4.x 格式创建压缩文件”），
因此 `rar4.rar` 是按 RAR4 容器格式写出的 **stored** 归档（method `0x30`），
并用 RARLAB 官方 `UnRAR.exe` 7.11 验证：

- `UnRAR.exe t tests\fixtures\rar\rar4.rar` → `All OK`（exit 0）
- `UnRAR.exe x ...` 后 4 个文件内容哈希与下表一致（exit 0）

`rar4.rar` 未包含单独的 `dir` 目录条目（只有文件条目 `dir\note.txt`），
其余四个 RAR5 归档包含 `dir` 目录条目。若以后有 WinRAR 6.x 生成的真实压缩
RAR4 样本，可替换此文件，只要保持相同内容与哈希。

## 预期条目与 SHA-256

| 条目（归一化路径） | 字节数 | SHA-256 |
|:--|--:|:--|
| `binary.bin` | 4096 | `c8f5d0341d54d951a71b136e6e2afcb14d11ed8489a7ae126a8fee0df6ecf193` |
| `dir/note.txt` | 32 | `9ec9a462e22b4a21ef95939243dd56cb186542f92639d045d7c9e94658f9dfe4` |
| `empty.txt` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `hello.txt` | 34 | `e632c38ff8faa698f3fdb1941254abd075fdfc8467cc7e85290e2fe199c386a8` |

RAR5 归档另含目录条目 `dir`；`rar4.rar` 不含。RAR 内部路径使用反斜杠
（`dir\note.txt`），引擎/测试需归一化为 `/`。

## 归档文件 SHA-256

| 文件 | 字节数 | SHA-256 |
|:--|--:|:--|
| `rar4.rar` | 4357 | `8ab77462d8b0eaa6b8250718300e711cb2f0a7a791b3d2f930ee6d1d08e09bd2` |
| `rar5.rar` | 590 | `419dbb5f4d37cf564cbe809bfa0d99e77a326b8f590e9d0258bbf22e11ca3a23` |
| `solid.rar` | 616 | `432f6e9658298c4d78ab33505efb869616a3953e9da55f8b18ba6fd4fece2b26` |
| `encrypted.rar` | 1022 | `b692f9f8f2e367d4a4c1ba027dcc2ae3c5fdb47810f6daa9bc9a579ba1186acf` |
| `encrypted-content.rar` | 846 | `40c362cbf3e1611c011fc3aab68d0f2e3f683cc0d538d79c7fc2d45a3b54ecc5` |
