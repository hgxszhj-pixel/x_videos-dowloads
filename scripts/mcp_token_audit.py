"""MCP tool-schema token audit — 量这套 harness 的 MCP 工具定义到底占多少上下文。

规则:
  - 逐个 spawn 已配置的 MCP server(stdio)→ `initialize` → `tools/list`
  - 每个工具按 `name` + `description` + `inputSchema` 的 JSON 序列化计 token
  - 另算「常驻成本」= 只有工具名字的 token 数(Claude Code 把 schema deferred 了,
    系统提示里常驻的只有名字)
  - per-project 禁用名单(`~/.claude.json` → `projects.<path>.disabledMcpServers`)
    里的 server 照常统计 —— 本脚本量的是「全机配置」,不是「本会话生效」

设计(仿 openloops_schema.py 的风格):
  - 纯 stdio + MCP SDK,不依赖 Claude Code 运行中的会话
  - 输出 JSON 到 `--out-dir`(默认 `~/.cache/mcp-token-audit/`),**不写仓库**,
    免得每次跑都把工作区搞脏
  - 单个 server 起不来只记一行 ERR,不影响其余统计

Why: Anthropic 的 code-execution-with-MCP 文章用「150,000 → 2,000 tokens」论证
Code Mode 的必要性(https://www.anthropic.com/research/code-execution-with-mcp)。
本机实测同口径:276 个工具全量载入 60,525 token,但 Claude Code deferred schema ⇒
真实常驻只有 3,331 token,差 45 倍 ⇒ **不需要上 Code Mode**。
详见 `docs/notes/code-mode-assessment-2026-11-25.md`。

How to apply: 装了新的 MCP server / 插件后复跑一次,对比
`~/.claude/projects/-Users-hgxszhj-x-videos-dowloads/memory/mcp-agent-trim-2026-10-15.md`
里的实测表;常驻名字涨太多就把它加进本项目的 `disabledMcpServers`。
"""

import asyncio
import json
import os
import sys

import tiktoken
from mcp import ClientSession, StdioServerParameters
from mcp.client.stdio import stdio_client

HOME = os.path.expanduser("~")
CONFIG = os.path.join(HOME, ".claude.json")
MCP_JSON = os.path.join(HOME, ".mcp.json")
ENC = tiktoken.get_encoding("cl100k_base")

# Plugin-provided servers are not in ~/.claude.json; take them from
# `claude mcp list` output (already resolved by the CLI).
PLUGIN_SERVERS = [
    (
        "plugin:context-mode",
        "node",
        [
            f"{HOME}/.claude/plugins/cache/context-mode/context-mode/1.0.169/start.mjs"
        ],
        {},
    ),
    (
        "plugin:oh-my-claudecode",
        "node",
        [
            f"{HOME}/.claude/plugins/cache/omc/oh-my-claudecode/5.3.0/bridge/mcp-server.cjs"
        ],
        {},
    ),
]


def load_configured() -> list[tuple[str, str, list[str], dict]]:
    with open(CONFIG, encoding="utf-8") as fh:
        raw = json.load(fh)

    scopes = []
    user = raw.get("mcpServers") or {}
    if user:
        scopes.append(("user", user))
    for path, proj in (raw.get("projects") or {}).items():
        servers = proj.get("mcpServers") or {}
        if servers:
            scopes.append((f"project:{path.rsplit('/', 1)[-1]}", servers))

    # project scope = `.mcp.json`(家目录那份覆盖整个 home 下所有项目)
    # 不读它会漏掉 codegraph / mempalace —— 2026-11-28 实测踩过。
    if os.path.exists(MCP_JSON):
        with open(MCP_JSON, encoding="utf-8") as fh:
            mcp_json = json.load(fh)
        servers = mcp_json.get("mcpServers") or {}
        if servers:
            scopes.append(("mcpjson", servers))

    out = []
    seen = set()
    for scope, servers in scopes:
        for name, cfg in servers.items():
            cmd = cfg.get("command")
            if not cmd:
                continue
            args = list(cfg.get("args") or [])
            key = (name, cmd, tuple(args))
            if key in seen:  # 同名同 endpoint 的重复定义只算一次
                continue
            seen.add(key)
            out.append(
                (
                    f"{scope}/{name}",
                    cmd,
                    args,
                    dict(cfg.get("env") or {}),
                )
            )
    return out


async def probe(label, cmd, args, env, timeout=90.0):
    params = StdioServerParameters(
        command=cmd,
        args=args,
        env={**os.environ, **(env or {})},
    )
    async with stdio_client(params) as (read, write):
        async with ClientSession(read, write) as session:
            await asyncio.wait_for(
                session.initialize(), timeout=timeout
            )
            tools = []
            cursor = None
            while True:
                result = await asyncio.wait_for(
                    session.list_tools(cursor=cursor), timeout=timeout
                )
                tools.extend(result.tools)
                cursor = getattr(result, "nextCursor", None)
                if not cursor:
                    break
            return tools


def tool_tokens(tool) -> int:
    payload = {
        "name": tool.name,
        "description": tool.description or "",
        "inputSchema": tool.inputSchema,
    }
    return len(ENC.encode(json.dumps(payload, ensure_ascii=False, separators=(",", ":"))))


async def main() -> int:
    servers = load_configured() + PLUGIN_SERVERS
    results = []
    for label, cmd, args, env in servers:
        try:
            tools = await probe(label, cmd, args, env)
        except Exception as exc:  # noqa: BLE001 - report, do not abort
            results.append((label, None, 0, 0, f"{type(exc).__name__}: {exc}"[:120]))
            print(f"[skip] {label}: {type(exc).__name__}", file=sys.stderr)
            continue
        sizes = sorted(
            ((tool_tokens(t), t.name) for t in tools), reverse=True
        )
        results.append((label, len(tools), sum(s for s, _ in sizes), sizes, None))
        print(f"[ok]   {label}: {len(tools)} tools", file=sys.stderr)

    ok = [r for r in results if r[4] is None]
    print()
    print(f"{'server':<34} {'tools':>6} {'tokens':>10}")
    print("-" * 52)
    for label, count, tokens, sizes, err in results:
        if err:
            print(f"{label:<34} {'ERR':>6} {err}")
        else:
            print(f"{label:<34} {count:>6} {tokens:>10,}")
    print("-" * 52)
    total_tools = sum(r[1] for r in ok)
    total_tokens = sum(r[2] for r in ok)
    print(f"{'TOTAL':<34} {total_tools:>6} {total_tokens:>10,}")

    print("\nlargest single tool schemas:")
    flat = [(tok, label, name) for label, _c, _t, sizes, _e in ok for tok, name in sizes]
    for tok, label, name in sorted(flat, reverse=True)[:12]:
        print(f"  {tok:>7,}  {label}/{name}")

    # Claude Code defers MCP schemas: only the tool NAMES are always resident.
    # Measure that always-on cost the same way.
    name_lines = "\n".join(
        f"mcp__{label.replace('/', '_')}___{name}" for label, _c, _t, sizes, _e in ok for _tok, name in sizes
    )
    name_tokens = len(ENC.encode(name_lines))
    print(f"\nalways-on cost (deferred tool NAME list, {total_tools} names): {name_tokens:,} tokens")

    out_dir = os.path.expanduser("~/.cache/mcp-token-audit/")
    os.makedirs(out_dir, exist_ok=True)
    out = os.path.join(out_dir, "mcp_token_audit.json")
    with open(out, "w", encoding="utf-8") as fh:
        json.dump(
            {
                "total_tools": total_tools,
                "total_tokens": total_tokens,
                "per_server": [
                    {
                        "server": label,
                        "tools": count,
                        "tokens": tokens,
                        "largest": [{"name": n, "tokens": t} for t, n in sizes[:8]],
                        "all_names": [n for _t, n in sizes],
                    }
                    for label, count, tokens, sizes, _e in ok
                ],
            },
            fh,
            indent=2,
            ensure_ascii=False,
        )
    print(f"\njson: {out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(asyncio.run(main()))
