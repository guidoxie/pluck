# 领域文档（Domain Docs）

说明工程技能在探索本代码库时应如何读取与遵循领域文档。

本仓库采用**单上下文（single-context）**布局。

## 探索代码前先阅读以下文档

- 仓库根目录的 **`GLOSSARY.md`**；或者
- 若根目录存在 **`GLOSSARY-MAP.md`**，它指向各上下文独立的 `GLOSSARY.md`，按需阅读与当前主题相关的文件。
- **`docs/adr/`**：阅读涉及即将改动区域的架构决策记录（ADR）。在多上下文仓库中，还需检查 `src/<context>/docs/adr/` 下的上下文级决策。

如果这些文件尚不存在，请**静默继续**。不要提示它们缺失，也不要建议预先创建它们。`/domain-modeling` 技能（可通过 `/grill-with-docs` 和 `/improve-codebase-architecture` 触发）会在真正明确术语或落地决策时按需延迟创建。

## 目录结构

单上下文仓库（本仓库当前采用）：

```
/
├── GLOSSARY.md
├── docs/adr/
│   ├── 0001-event-sourced-orders.md
│   └── 0002-postgres-for-write-model.md
└── src/
```

多上下文仓库（根目录存在 `GLOSSARY-MAP.md` 时）：

```
/
├── GLOSSARY-MAP.md
├── docs/adr/                          ← 系统级决策
└── src/
    ├── ordering/
    │   ├── GLOSSARY.md
    │   └── docs/adr/                  ← 上下文级决策
    └── billing/
        ├── GLOSSARY.md
        └── docs/adr/
```

## 使用术语表中的词汇

当你的输出涉及领域概念（如 Issue 标题、重构方案、问题假设、测试名称）时，请使用 `GLOSSARY.md` 中定义的规范术语，不要随意换成术语表明确规避的同义词。

如果所需概念尚未出现在术语表中，这是一个信号：要么你在引入项目未使用的词汇（应重新斟酌），要么存在真实的领域概念缺口（记录下来供 `/domain-modeling` 补充）。

## 显式标出 ADR 冲突

如果你的方案与现有 ADR 相冲突，请明确指出，不要静默覆盖：

> *与 ADR-0007（事件溯源订单）存在冲突，但值得重新讨论，因为……*
