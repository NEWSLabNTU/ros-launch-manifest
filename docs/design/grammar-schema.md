# Design proposal: a declarative grammar schema as the single source of truth for the contract format

Status: draft for review.
Grounded in ros-launch-manifest v0.3.36 (`GRAMMAR_VERSION` 0.3.36).

## 1. Summary

The contract grammar is defined today by a Rust table (`types/src/field_table.rs`, `FIELDS`) and by an 8,541-line hand-written parser (`types/src/parse.rs`) that walks `yaml-rust2` values. The table says which keys are legal in which context and what kind of statement each makes. The parser says what shape each value has. The two agree because people keep them in agreement.

This proposal moves the declarative half of the grammar into one schema file, `grammar/contract.schema.yaml`, and generates everything that today restates it: the key table, a typed syntax tree with its walker, the format reference, and JSON Schema exports for editors and non-Rust validators. The semantic half (units, substitution, predicates, the checker's rules, lowering into the model) stays hand-written. It is written against the generated syntax tree instead of raw YAML.

## 2. What exists today

| Concern | Where | Declarative today? |
|---|---|---|
| Legal keys per context, kind, layer, status, since, docs, removal messages | `field_table.rs` (`FIELDS`, `SINCE`, `DEPRECATED_IN`) | Yes, as Rust data |
| Value shapes (scalar or map form, lists, the `N / W` string form, enums) | `parse.rs`, per key | No, as code |
| Required against optional, exclusive keys | `parse.rs` | No, as code |
| Unit dimensions, `$(param)` / `$(let)` substitution | `parse.rs` helpers + `rlx::dim` | Partly: the dimension is a call argument |
| Source positions for diagnostics | `span.rs`: a path to byte-range index built by scanning the text | Separate from the parse |
| Format reference | `render_markdown()`, drift-tested against `docs/format-reference.md` | Generated |
| Old-spelling rewrites | `migrate.rs` (5,194 lines) | No, as code |
| Cross-field and graph rules | `check` crate | No, and correctly so |

The starting point is two decisions already made. play_launch phase 69 made the grammar enumerable: one table, an unknown key an error, and the format reference generated from it with a drift test, which stopped documentation drift. [contract-verification.md](../contract-verification.md) chose manual parsing over Serde so every diagnostic keeps its source position. This proposal keeps both and applies the first one level down, to value shapes; what a value MEANS is [contract-semantics.md](contract-semantics.md)'s subject, not this one's.

## 3. Goals and non-goals

Goals:

1. One file states, for every context, its keys, each key's value shape and every attribute the table carries today.
2. The parser cannot accept or refuse a key, or a value form, that the schema does not state. The same holds for the docs and the exported schemas.
3. Diagnostics stay as good as today: the source position, the replacement for a removed key, and the `play_launch migrate` pointer.
4. Tools outside Rust can validate a contract with no rlm build: an editor with a YAML language server, Python in nano-ros CI. For nano-ros this also makes the key inventory (which keys exist, their kind and layer) a data file, and a grammar bump one file's diff.
5. The build stays pure Rust and pure cargo. No Go, JVM or Node toolchain is needed to build or to consume.

Non-goals:

- Expressing the checker's semantic rules in the schema. They stay code, written against typed input.
- Replacing `rlx` or its unit system. The schema names a dimension; `rlx` checks it.
- A schema for the resolved model (`ros-launch-manifest-model`). That is a later, separate step.
- Changing the contract language. The first release of this work must parse exactly what v0.3.36 parses.

## 4. Design

### 4.1 The schema file

The file is YAML because contracts are YAML and contributors already read it. Its vocabulary is deliberately small, and every construct maps to JSON Schema without loss of shape (section 4.5).

The example shows the shape of the file. Its versions, docs and removal messages are illustrative, not copied from the table; the importer (stage S0) writes the real ones.

```yaml
grammar_version: 0.3.36

dimensions: [time, frequency, count, speed, length, acceleration, jerk, ratio]

types:
  # A reusable value shape. `forms` lists the accepted spellings of one value.
  bound:
    forms:
      - scalar: { quantity: time, subst: true }      # max_latency: 50 ms
      - map: Budget                                  # max_latency: { duration: 50 ms, source: ... }
  loss_bound:
    forms:
      - string: { pattern: "N / W", parse: loss_ratio }   # drop: 2 / 10
      - map: Drop                                          # drop: { max: 2, in: 10 }

contexts:
  Endpoint:
    label: "pub/sub/cli.<endpoint>"
    layer: core
    extensible: false
    keys:
      max_latency:
        type: bound
        kind: requirement
        since: 0.3.48
        doc: "Subscriber: the longest delay of a delivered sample over one hop."
      max_transport_ms:
        removed:
          since: 0.1.60
          doc: "Renamed `max_transport:` with a unit. `play_launch migrate <contract> --write` rewrites it."
          rewrite: { to: max_transport, value: "{v} ms" }   # optional: drives migrate when mechanical
      fault_reaction:
        type: { map: OnViolation }
        kind: requirement
        layer: safety
        doc: "..."
  Drop:
    label: drop
    keys:
      max:             { type: { quantity: count }, kind: requirement, required: true, doc: "..." }
      in:              { type: { quantity: count }, kind: requirement, required: true, doc: "..." }
      max_consecutive: { type: { quantity: count }, kind: requirement, doc: "..." }
    rules:
      - exclusive: []            # structural constraints the schema can state
  Topics:
    named_map: Topic             # keys are author-chosen names; no allowlist applies
```

The vocabulary:

| Construct | Meaning |
|---|---|
| `str`, `bool`, `int`, `enum: [..]` | Plain scalars |
| `quantity: <dim>` | A number with a unit of that dimension, checked by `rlx` |
| `subst: true` | `$(param)`, `$(var)` and `$(let)` are accepted here (the unit rule for references applies) |
| `map: <Context>` | A nested mapping governed by another context |
| `list: <type>` | A sequence |
| `named_map: <Context>` | A mapping whose keys are author-chosen names (nodes, topics, params). The allowlist never applies to it |
| `forms: [..]` | One value with several spellings. Each form is tried by its YAML node kind (scalar, string pattern, map, list), never by trial parsing. Two forms of the same node kind are a schema error |
| `parse: <hook>` | A named leaf parser implemented in Rust (for example `loss_ratio`, `predicate`). The generator refuses an unknown hook name |
| `required`, `default` | Presence |
| `rules: exclusive / requires_one_of / implies` | The few structural constraints between sibling keys that are plain to state |
| key attributes | `kind` (the value kinds of contract-semantics.md 2.1), `layer`, `since`, `doc`, `by_endpoint` (the `min_rate` / `max_rate` case), `removed { since, doc, rewrite? }` |
| context attributes | `label`, `layer`, `extensible` (an extension may add parameter keys here) |

A schema file that breaks these rules is refused by the generator. The rules are: two forms of one node kind, an unknown context or hook, a `since` later than `grammar_version`, a live key without `kind`, and a removed key with no message. The generator also validates the file against a meta-schema shipped beside it.

### 4.2 The generator

The generator is a new workspace crate, `ros-launch-manifest-grammar-gen`. It runs as a cargo `xtask`-style binary, not a build script. Its outputs are committed, and a test fails when the committed outputs differ from a fresh generation, which is the mechanism `render_markdown()` uses today. Committing the outputs keeps `cargo build` of every consumer free of the generator and reviewable in diffs.

Outputs:

1. `types/src/generated/fields.rs`: `FIELDS`, `SINCE`, the removed rows and `GRAMMAR_VERSION`, with the same public API the table has today, so the `check` crate and play_launch see no change.
2. `types/src/generated/syntax.rs`: one struct per context, holding `Spanned<T>` fields, and one walker per context (section 4.3).
3. `docs/format-reference.md`: the current renderer, moved to read the schema.
4. `schema/contract.draft07.json`: for editors. The YAML language server supports draft 7 and older. It carries `markdownDescription` for hover text and `deprecationMessage` for removed keys.
5. `schema/contract.2020-12.json`: for validators (Python `jsonschema`, `jsonschema` in Rust tests, nano-ros CI).

### 4.3 The generated syntax layer

Parsing becomes two stages.

Stage 1, generated: YAML to a syntax tree. For each context the walker:

- refuses an unknown key, pointing at its position, and for a removed key gives the stored message;
- dispatches a multi-form value by its node kind;
- checks presence and the sibling rules;
- converts leaves through the shared helpers that exist today (`yaml_duration_at`, `yaml_rate_at`, `read_reference`) or through a named hook;
- records a span for every node.

The output is `Syntax<Context>` structs whose fields are typed (`Spanned<Bound>`, `Option<Spanned<Drop>>` and so on).

Stage 2, hand-written: the syntax tree is lowered into the semantic types in `types.rs` that the checker, `derive` and `sched` consume today. This is where substitution resolution, unit evaluation, predicate evaluation and any rule that needs more than one context live.

This split matches what the parser already does inside each function, and makes the line explicit. Today one function both decides that `drop` may be `N / W` and computes what `N / W` means. After the change the first decision is generated and the second is not.

Spans, the reason contract-verification.md gives for parsing by hand, are kept: today `span.rs` re-scans the text to map a key path to a byte range. The generated walker attaches spans while walking. `yaml-rust2`'s marked parser gives node positions directly, so the separate index can be retired once every context is generated. Until then both exist, and a test compares their positions on the corpus.

### 4.4 What stays hand-written

- Leaf hooks: duration and rate parsing, the `N / W` form, `$(...)` references, predicates (`when:`, `guard.holds`), unit checks through `rlx`.
- Lowering into the semantic types (`types.rs`, `bound.rs`, `qos.rs`, `values.rs`).
- The checker's rules (`check` crate).
- Rewrites that are not mechanical. A removed key with `rewrite:` gets its `migrate` rule generated. The rest keep their hand-written code in `migrate.rs`, which keys on the generated removed rows so that a rewrite for a key the schema does not know is a compile error.
- The extension mechanism (`rlx` `.rlx` files). The schema marks which contexts are `extensible` and the walker calls the existing `extension_keys` there.

### 4.5 Mapping to JSON Schema

| Schema construct | JSON Schema |
|---|---|
| context | `object` with `properties`, `additionalProperties: false` |
| `named_map` | `object` with `additionalProperties: {$ref}` |
| `forms` | `oneOf`, whose branches are disjoint by `type`, so a validator never sees two matches |
| `quantity: <dim>` | `string` with a unit `pattern`, plus `x-rlm-dim` |
| `subst: true` | the `pattern` also admits `$(...)` |
| `enum`, `list`, `required`, `default` | the same keywords |
| `exclusive` / `requires_one_of` | `not: {required: [..]}` / `oneOf` of `required` sets |
| `kind`, `layer`, `since`, `by_endpoint` | `x-rlm-kind`, `x-rlm-layer`, `x-rlm-since`, `x-rlm-by-endpoint` |
| removed key | a property whose schema is `false`, with `deprecationMessage` / `x-rlm-removed` carrying the message |
| `doc` | `description` and `markdownDescription` |

What the export cannot carry is stated in the export's own `description`: the dimension check (only the unit spelling is checked), what a substitution resolves to, predicate meaning, and every checker rule. An external validator therefore answers whether a contract is well-formed. It does not answer whether the contract holds; only `rlm check` answers that.

An optional `jsonschema` custom keyword (`x-rlm-dim`) can be offered to Rust users later, so that dimension spelling is checked outside the parser too.

### 4.6 Versioning

- `grammar_version` in the schema file is the one version number. `GRAMMAR_VERSION` and the format reference header are generated from it.
- `since` per key replaces the separate `SINCE` table, which disappears as a hand-kept list.
- A removed key stays in the schema with its message for as long as the table keeps it today. The same policy applies, now written where the key was.
- The exported JSON Schemas carry `$id` with the grammar version, so an editor can pin the version a contract's `rlm:` header names.

- **Keys an author names never meet keys rlm adds.** Where a map's keys are chosen by the author, rlm adds no key beside them. The platform file's `measured:` and `requires:` are keyed by target (`host`, a board's name; host-facts.md). `measured:` keeps its four older keys (`links`, `timers`, `paths`, `ages`), which cannot name a target in either section, and rlm never adds another direct child of `measured:` or `requires:`. A new category goes inside a target section (`measured.<target>.callbacks`) or into an existing one, so a board's name can never collide with a future key.

### 4.7 Verification

1. Import round trip (stage 1 only): a one-time importer writes the schema file from today's `FIELDS` and `SINCE`. A test regenerates `FIELDS` from the schema and asserts it equals the current table row for row before the source of truth moves.
2. Meta-schema: the schema file validates against its meta-schema in CI.
3. Drift: every generated file is regenerated in a test and compared byte for byte.
4. Differential corpus: every contract in rlm's tests, play_launch's examples, nano-ros's examples and the safety island goes through both the generated walker and `jsonschema` with the 2020-12 export. Accept/refuse must agree, and every disagreement is a defect in either the schema or the walker. The same corpus is what `scripts/key_inventory.py` already walks.
5. Equivalence during migration: while a context is being moved, the old hand-written function and the new generated walker both run in a test over the corpus. They must produce equal semantic values, or the same diagnostic class at the same position.
6. Diagnostic quality: the existing tests that assert error text keep passing. The walker's messages are generated from the same templates the parser uses today.

## 5. Migration plan

Each stage ships on its own and leaves the language unchanged.

| Stage | Work | Exit criterion |
|---|---|---|
| S0 | Write the meta-schema and the importer. Generate `contract.schema.yaml` from `FIELDS` + `SINCE` | Round-trip test green; no parser change |
| S1 | Add value shapes to the schema for every context. Generate the JSON Schema exports and the format reference from the schema | Differential corpus green against the current hand parser (the export accepts exactly what the parser accepts) |
| S2 | Generate the syntax layer for two small leaf contexts (`qos`, `drop`). Lower them by hand | Equivalence test green for those contexts; error-text tests unchanged |
| S3 | Widen context by context, leaves first, `Manifest` last | All contexts generated; `parse.rs` holds only lowering and hooks |
| S4 | Flip the source: `field_table.rs` and `SINCE` become generated; retire `span.rs`'s index | Drift tests own all outputs; the hand table is deleted |
| S5 (optional) | Generate the mechanical `migrate` rules from `rewrite:` | `migrate.rs` keeps only non-mechanical rewrites |

## 6. Alternatives considered

| Option | Why not the source of truth |
|---|---|
| JSON Schema 2020-12 as the source | Rust code generation (`typify`) handles `oneOf` and multi-form values poorly, and its improved version is still in development. Metadata needs `x-` keywords. The YAML language server reads only draft 7. Kept as an output |
| JSON Type Definition (RFC 8927) | Only tagged unions, so it cannot state a scalar-or-map value. The tooling has not been released since 2021 |
| CUE | The most expressive. In Rust only through `cue-rs`, which builds the Go runtime (Go 1.24+) and is marked experimental |
| Nickel | A native Rust interpreter with contracts as schemas, but no Rust type generation and a large runtime dependency. Metadata would sit outside the language |
| KCL | Rust core and `kcl vet` for YAML, but a heavy dependency with an uncertain Rust SDK, and no Rust type generation |
| Pkl | Needs the `pkl` binary at build time |
| Smithy, TypeSpec | Built for service APIs; JVM and Node toolchains |
| Keep the Rust table, add `schemars` | Gives a JSON Schema from Rust types, but the shapes still live in hand code and the export only covers what the types happen to say. This is the code-first approach the proposal moves away from |

## 7. Risks and open questions

1. Diagnostic quality is the main risk. The hand parser has many key-specific messages. Proposal: the schema may attach a `message:` to a form or a constraint, and the equivalence test (5) stops a context from moving while any message regresses.
2. Generated code size. Roughly one struct and one walker per context (about 50). Estimate 6,000 to 9,000 lines generated, committed. That is acceptable if reviewers can skip it. Mark it `linguist-generated`.
3. Two node kinds sharing a form. The rule "forms disjoint by node kind" may not hold for every value today, for example a string that is either a duration or a reference. Those become one `string` form with a hook. S1 finds all of them.
4. The `Manifest` context mixes core and safety keys and includes nested manifests (`includes:`). Its walker is the largest. It goes last.
5. Who publishes the JSON Schema to consumers. Proposal: ship it inside the `ros-launch-manifest-types` crate (`include_str!`) and as a release asset, so nano-ros can read it at the pinned tag.
6. The YAML schema file format. YAML keeps it close to contracts. RON or KDL would give stricter syntax, at the cost of a second notation for contributors. Recommendation: YAML plus the meta-schema.

## 8. Effort

| Piece | Estimate |
|---|---|
| Meta-schema + importer (S0) | Small: under 1,000 lines |
| Value shapes for ~50 contexts + exports (S1) | Medium: the schema file grows to about 3,000 lines; the exporter is under 1,000 |
| Walker generator (S2) | Medium: 2,000 to 3,000 lines including templates for diagnostics |
| Context-by-context migration (S3) | The largest part: proportional to `parse.rs`'s 8,500 lines; each context is an independent change |
| Flip and cleanup (S4, S5) | Small |
