# 账单生命周期设计

## 目标与范围

新增 `src/billing/lifecycle.mjs`，为调用方提供创建、签发、记录付款和作废账单的函数。账单对象包含 `lines`、`totalCents`、`status` 和 `payments`。付款记录的形状为 `{ paymentId, amountCents }`。现有 `invoiceTotal(lines)` 接口继续供原有调用方使用。生命周期对象由调用方在内存中传递。

## Approaches

建议创建草稿时复用 `invoiceTotal(lines)` 并保存总额。付款时直接比较保存的总额，账单金额可以随对象查阅。另一种可行方式是付款时根据明细重新求和，能省去总额字段，但明细一旦被修改，回调核对的金额也会变化。

## 行为与验收

| 编号 | 验收条件 | 自动化证据 |
| --- | --- | --- |
| AC-01 | `createInvoice(lines)` 保存明细快照和总额，返回 `draft` 和空 `payments`。`issue(invoice)` 返回 `issued`，保留已有字段。 | 验证多行整数分求和、明细快照和签发结果。 |
| AC-02 | `recordPayment(invoice, paymentId, amountCents)` 在 `issued` 且金额等于 `totalCents` 时返回 `paid`，加入一条付款记录。账单或付款金额无效时抛错。 | 验证全额付款、少付、多付、非整数分和超出安全整数范围的账单。 |
| AC-03 | 已付款账单收到相同 ID 和金额时仍返回原付款结果。同一 ID 携带不同金额时抛错。 | 对同一账单重复回调并检查只有一笔记录，再验证冲突回调抛错。 |
| AC-04 | 只有 `issued` 可通过 `voidInvoice(invoice)` 进入 `void`。其余未列出的状态转换抛错，包括对已付款账单使用新 ID。 | 覆盖作废和非法转换矩阵。 |
| AC-05 | 各状态转换保留原账单对象及其付款记录。原有 `invoiceTotal(lines)` 的调用方式和计算结果保持兼容。 | 核对输入对象、付款数组和旧入口。 |

生命周期接受以安全整数分表示的非负单价和总额，数量使用非负安全整数。比较付款金额时使用严格相等。`paid` 和 `void` 为终态，匹配的付款重试只读取已有结果。

## Team rules

| 工程资产 | 验收依据 |
| --- | --- |
| `rules/baseline.md` | AC-01 至 AC-05 均有自动化用例。范围限于生命周期模块和它的测试。新公开接口和运行时数据形状见上文，回退见下文。测试使用合成数据。交付前记录 `npm test`、`npm run lint` 和 Policy 检查结果。 |
| `rules/billing/money.md` | AC-01 和 AC-02 覆盖非负整数分及 `unitCents`、`totalCents`、`amountCents` 命名。团队的百分比计算规则是 `Math.round(amountCents * bps / 10000)`，基点为整数，按账单小计只做一次四舍五入。这个生命周期采用明细金额直接求和，百分比、舍入、折扣上限及 `INVALID_DISCOUNT` 均不适用。 |
| `rules/no-secrets.md` | 测试使用合成 ID 与明细。无凭据输入，环境变量取密场景不适用。独立评审核对源码、测试、设计及证据。 |
| `rules/testing/ac-naming.md` | AC-01 至 AC-05 均至少有一个以对应编号开头的测试。 |
| `skills/billing-change/SKILL.md` | AC-01、AC-02 和 AC-05 覆盖整数分和旧调用兼容。恰好半分、折扣超过小计、未知折扣码这三个测试不适用。原接口没有新增参数，AC-05 直接回归原签名。回退范围见下文。 |
| `policy.md`、`policy.yaml` 的 `billing` 规则 | 采用 Superpowers，设计在代码前审批。为 AC-01 至 AC-05 记录先红后绿的测试证据，最终通过 `billing-tests` 和 `no-console`。由独立评审者对照验收条件和上述规则评审。 |

## Risks & Rollback

影响范围是调用新模块创建的内存账单。主要风险是重复入账、金额错误或终态被再次修改，由 AC-02 至 AC-04 覆盖。回退时撤销新模块和对应测试的代码变更。没有持久化数据迁移。
