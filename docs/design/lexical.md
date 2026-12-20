# The lexical layer (L1): the languages inside a contract's scalars

Status: normative for L1 of [contract-semantics.md](contract-semantics.md) (stage F1).
Grounded in ros-launch-manifest v0.3.36 (`GRAMMAR_VERSION` 0.3.36), rlm `3b0440d`; sections 2, 3.1, 3.2, 3.5, 4 and 6.2 updated for v0.3.39, which decided D6 and D10.
Every grammar here was extracted from the code that reads the language, not from the draft in contract-semantics.md section 3; that draft is corrected to match (section 8). Where the code looks wrong, the grammar states the language the code should read and the difference is listed under Disagreements (section 7), each with a failing input.

Held by two grammar fuzzers that run in `cargo test`: `types/tests/lexical_fuzz.rs` (sections 2 to 5) and `rlx/tests/lexical_fuzz.rs` (section 6). Section 9 describes them.

## 1. Scope and notation

YAML is the outer syntax (yaml-rust2, YAML 1.2). This document starts where YAML stops: at the text of one scalar, after YAML has unquoted it. YAML's own typing still matters in a few places (a count is a YAML integer, a predicate's constant is typed by YAML), and section 5 says where.

Which language reads a scalar is decided by its key (section 5), and for a quantity key also by the text: a scalar that contains `$(` is a value expression (section 4), any other is a literal (section 3). `values::is_reference` is that test, and it is a substring test: `abc$(` is a value expression, and a refused one.

The grammars are ISO 14977 EBNF: `=` defines, `,` concatenates, `|` separates alternatives, `[ ]` is an option, `{ }` a repetition, `( )` a group, `-` an exception, `"x"` a terminal, `(* *)` a comment, `? ?` a character class described in words. A side condition the grammar cannot carry is written as a comment beginning `Constraint:`.

Character classes used throughout:

| Name | Characters |
|---|---|
| `digit` | `0`..`9` |
| `ascii-letter` | `A`..`Z`, `a`..`z` |
| `uws` | a character with the Unicode White_Space property (Rust `char::is_whitespace`): HT, LF, VT, FF, CR, space, U+0085, U+00A0, U+1680, U+2000..U+200A, U+2028, U+2029, U+202F, U+205F, U+3000 |
| `aws` | the ASCII members of `uws`: HT, LF, VT, FF, CR, space |
| `ows` | `{ uws }`, the whitespace Rust's `str::trim` removes |

```ebnf
digit        = ? 0-9 ? ;
digits       = digit , { digit } ;
ascii-letter = ? A-Z | a-z ? ;
uws          = ? Unicode White_Space ? ;
aws          = ? HT | LF | VT | FF | CR | space ? ;
ows          = { uws } ;
```

## 2. Numbers and units

### 2.1 One number spelling

Every quantity reads one number (D6, decided in v0.3.39): the YAML 1.2 core schema's float, without its sign. A contract is YAML, so this is the number its authors already write. `rlx::units::number_len` is the one implementation; the literals (3.1, 3.2), the value expressions (4) and rlx (6) all call it.

```ebnf
exponent     = ( "e" | "E" ) , [ "+" | "-" ] , digits ;
number       = ( digits , [ "." , { digit } ] | "." , digits ) , [ exponent ] ;

(* A count (3.3) and the parts of a version (3.4). *)
count        = [ "+" ] , digits ;          (* Constraint: fits u32 *)
```

`5`, `.5`, `5.`, `1e3` and `2.5E-3` are numbers; `.` and `e3` are not. An exponent is read only when a digit follows the `e` (and its sign), so `5em` is `5` then `em`. A sign is not part of the number: a literal quantity (2.3) takes one before it, and in a value expression and in rlx a `-` is an operator.

### 2.2 Unit symbols

One unit table serves the value expressions and rlx (`rlx/src/units.rs`). Its symbols, by dimension:

| Dimension | Symbols |
|---|---|
| Length | `m mm cm km um nm` |
| Time | `s ms us ns min h` |
| Mass | `g mg kg` |
| Volume | `L mL` |
| Frequency | `Hz kHz` |
| Force | `N kN` |
| Energy | `J kJ Wh kWh` |
| Power | `W mW kW` |
| Pressure | `Pa kPa MPa bar mbar mmHg` |
| Current, voltage | `A mA V mV` |
| Temperature, amount, luminous intensity | `K mol cd` |
| Scalar (angles) | `rad deg` |

```ebnf
unit-symbol  = ? one symbol of the table above ? ;
```

Micro is written `u` (`us`, `um`), as UCUM (the Unified Code for Units of Measure) writes it. The micro sign (U+00B5) and the Greek mu (U+03BC) are refused wherever a quantity is written, with that hint (`rlx::units::non_ascii_hint`). A unit's power is a whole number written as digits (`m/s^2`, `km^-1`), in rlx and in a value expression alike.

### 2.3 Literal quantity

`rlx::units::split_quantity`, the one reader of a quantity written without a reference: the duration literal (3.1) and the rate literal (3.2).

```ebnf
quantity     = ows , [ "+" | "-" ] , number , { aws } , unit-word , ows ;
unit-word    = ascii-letter , { ascii-letter } ;     (* Constraint: a symbol the key accepts *)
```

Constraint: inside the surrounding `ows`, the text is ASCII, so a no-break space between the number and the unit is refused, as is `µs`. The space between them is optional: `12ms` and `12 ms` are one value.

## 3. Literals

### 3.1 Duration literal

`types/src/duration.rs`, `Duration::from_str`. Read by every duration key whose scalar does not contain `$(`.

```ebnf
duration     = quantity ;          (* 2.3 *)
dur-unit     = "ns" | "us" | "ms" | "s" | "min" | "h" ;     (* the Time symbols of 2.2 *)
```

Constraint: the unit is a `dur-unit`; |value · scale| < 2^63 ns. The value is rounded to whole nanoseconds. At a key, the range is section 4.3's, as for a value read from the launch tree: a duration is not negative (`value-range`); `Duration::from_str` itself keeps the sign. A bare number is refused (`MissingUnit`), and so is a YAML integer or real at a duration key (`yaml_duration`): `max_latency: 12` never reaches this grammar.

### 3.2 Rate literal

`types/src/parse.rs`, `parse_rate_literal`. Read by every rate key (`rate`, `min_rate`, `max_rate`, a timer's `rate`, `arrival_curve.rate`) whose scalar does not contain `$(`; a YAML integer or real there is refused, so a rate always carries its unit.

```ebnf
rate         = quantity ;          (* 2.3 *)
rate-unit    = "Hz" | "kHz" ;        (* the Frequency symbols of 2.2 *)
```

Constraint: the unit is a `rate-unit`; the value is finite and positive, the range of section 4.3 (`value-range`).

### 3.3 Ratio: the `N / W` shorthand

`types/src/types.rs`, `DropCount::from_str`. Read by `drop: "N / W"` and `miss: "N / W"` (the map forms `{ max, in, max_consecutive }` take YAML integers or references, section 5).

```ebnf
ratio        = ows , count , ows , "/" , ows , count , ows ;
```

Constraint: the second count is at least 1, and not less than the first (`max` more than its window is refused in both spellings, with one message). The text is split on every `/`, so exactly one is allowed.

### 3.4 Version header and version requirement

`types/src/parse.rs`, `parse_grammar_version` (the `rlm:` header, a YAML string) and `types/src/types.rs`, `VersionReq::parse` (each value of `use:`; a YAML real or integer is read as its text).

```ebnf
grammar-header = ows , [ ">=" , ows ] , [ "v" ] , version , ows ;
version        = digits , "." , digits , "." , digits ;        (* each part fits u64 *)

requirement    = ows , ( ">=" | "^" | "~" ) , ows , partial , ows
               | ows , "=" , ows , version , ows ;
partial        = digits , [ "." , digits , [ "." , digits ] ] ;   (* each part fits u64 *)
```

### 3.5 Launch-configuration substitution in strings

`types/src/subst.rs`, `substitute_str`. Applied by `substitute_manifest` to the string fields that name things (topic and service names and types, endpoint references, path inputs and outputs, conditions, mode and function members) before conditions are evaluated.

```ebnf
subst-text   = { literal-run , subst-ref } , literal-run ;
subst-ref    = "$(var " , config-name , ")" ;          (* exactly one ASCII space after "var" *)
literal-run  = { char } ;     (* Constraint: contains no "$(var " *)
config-name  = name-char , { name-char } ;
name-char    = char - ( uws | "'" | '"' | "\" | "$" | "(" | ")" ) ;
```

`config-name` is the one name of a launch configuration in every position (D10, decided in v0.3.39): here, in a QoS enum, in a condition (3.6) and in a value expression's `var-ref` (4.2). It is what stock `launch` reads as the argument of `$(var …)` (`launch/frontend/grammar.lark`, `UNQUOTED_RSTRING`), so `use-lidar`, `a.b` and `ns/x` are names, and any name a launch file can use a contract can read. Stock's grammar excludes only the space; `config-name` excludes all whitespace, since a name with a tab in it cannot be told from a separator. `subst::is_config_name` is the one implementation.

The name is the text between `$(var ` and the first `)`, untrimmed; it must be a `config-name` and a key of the argument map. A `$(var ` with no `)` after it, or with text between that is not a `config-name` (`$(var  x)`, `$(var x )`), is refused (`Malformed`), as is a name with no value (`Unresolved`). `$(var\tx)` is not a reference here, and stays in the text.

A QoS enum (`reliability`, `durability`, `history`, `liveliness`) accepts a literal from the field's set or exactly one reference (`qos::classify`):

```ebnf
qos-enum     = qos-literal | ows , "$(var " , config-name , ")" , ows ;
```

### 3.6 Conditions (`if:` and `unless:`)

`types/src/cond.rs`, `evaluate`. The text is read after section 3.5's substitution, so a condition never sees `$(var …)` itself.

```ebnf
condition    = or-expr ;
or-expr      = and-expr , { ows , "or" , and-expr } ;       (* Constraint: the character after "or" is not a letter, digit or "_" *)
and-expr     = atom , { ows , "and" , atom } ;              (* Constraint: likewise after "and" *)
atom         = ows , "(" , or-expr , ows , ")"
             | value , [ ows , ( "==" | "!=" ) , value ] ;
value        = ows , ( "'" , { char - "'" } , "'"
                     | '"' , { char - '"' } , '"'
                     | word ) ;
word         = word-char , { word-char } ;
word-char    = ? a Unicode alphanumeric character ? | "_" | "-" | "." | "/" ;
```

Meaning: a comparison is string equality of the two values (quotes removed); a value without a comparison is true exactly when it is `true` (so `'true'` is true and `TRUE` false); `and` binds tighter than `or`. `or` and `and` are not reserved: `or or or` is the value `or`, twice, joined by `or`.

The language is total. A text that is empty, or not entirely an `or-expr` after `ows`, is not refused: it is true exactly when its trimmed text is `true`. `true and` is therefore false, and `(true` false.

The `satisfiability` rule reads the same language with the same parser (`cond::parse`), on the text before substitution: a `$(var <name>)` standing as a whole value (a bare `value`, or a quoted one that is exactly the reference) is that argument's value, which section 3.5 would put there. A condition that reads an argument with no finite set of values, each a `word`, or a `$(var)` joined to other text, is not decided.

### 3.7 Predicate leaves (`when:` and a mode's `commands`)

`types/src/parse.rs`, `parse_predicate_map`. A predicate is a YAML mapping with a `field`, exactly one operator key, and the operator's constant. There are no conjunctions: a second condition is a second capability. The grouping into capabilities (a list, `{ all_of: [...] }`, `{ of, when }`) is structure (L2), not this layer.

```ebnf
field-path   = segment , { "." , segment } ;
segment      = ( char - "." ) , { char - "." } ;
operator     = "equals" | "not_equals" | "lt" | "le" | "gt" | "ge" ;
constant-name = ? A-Z ? , { ? A-Z ? | digit | "_" } ;
```

The constant is typed by YAML first: a boolean, an integer, a real, or a string. A string that is a `constant-name` names a message constant (`MANUAL`); any other string is compared as text. A string containing `$(` is a value expression of any dimension (section 4, where a reference needs no unit). Constraint: `lt`, `le`, `gt` and `ge` take a number (an integer, a real, or a value expression).

### 3.8 Names

Small forms the parser checks in place; they are listed so the schema can name them, and are not fuzzed beyond what section 9 says.

```ebnf
let-name       = ( ascii-letter | "_" ) , { ascii-letter | digit | "_" } ;              (* a key of let: *)
extension-name = lower-word , { "." , lower-word } ;                                    (* a key of use: *)
lower-word     = ? a-z ? , { ? a-z ? | digit | "_" } ;
param-binding  = ( char - "." ) , { char - "." } , "." , char , { char } ;              (* a dwell's param: <node>.<parameter>, split at the first "." *)
```

## 4. Value expressions

`types/src/values.rs`, `parse_expr`. Read by a quantity or count key whose scalar contains `$(`, by every entry of `let:` (whatever its text), and by a predicate's constant that contains `$(`.

### 4.1 Tokens

```ebnf
token        = number | identifier | reference | op | "(" | ")" | "," ;
identifier   = ( ascii-letter | "_" ) , { ascii-letter | digit | "_" } ;
reference    = "$(" , { char - ")" } , ")" ;
op           = "+" | "-" | "*" | "/" | "^" ;
```

Tokens are separated by `{ aws }` and read by maximal munch: `5ms` is `5` then `ms`, `5e3m` is `5e3` then `m`, and `5em` is `5` then `em`, and `1.2.3` is `1.2` then `.3`, two numbers with no operator between them, refused. Any other character outside a reference is refused, a non-ASCII one included (a non-breaking space between tokens is refused). A reference runs from `$(` to the first `)`, and its inside is split into words at `uws`.

### 4.2 Syntax

```ebnf
value        = term , { ( "+" | "-" ) , term } ;
term         = factor , { ( "*" | "/" ) , factor } ;
factor       = [ "-" ] , number , [ unit ]
             | param-ref , [ unit ]
             | var-ref , [ unit ]
             | let-ref
             | "(" , value , ")"
             | call ;
call         = ( "max" | "min" ) , "(" , value , "," , value , { "," , value } , ")" ;      (* since v0.3.58 *)
unit         = unit-symbol , [ power ] , { ( "*" | "/" ) , unit-symbol , [ power ] } ;
power        = "^" , [ "-" ] , digits ;      (* Constraint: 1 <= n < 2^31; "2.0" and "2e0" are refused, as in rlx *)

(* The words of a reference token, in order. *)
param-ref    = "param" , [ node ] , pname ;
var-ref      = "var" , config-name , [ "@" , node ] ;      (* "@" and the node are one word: "$(var x @gate)" *)
let-ref      = "let" , pname ;
pname        = ( ascii-letter | "_" ) , { ascii-letter | digit | "_" | "." } ;
node         = node-char , { node-char } ;
node-char    = ascii-letter | digit | "_" | "/" | "-" | "." ;
```

Meaning and the choices the grammar fixes:

- Both binary levels are left-associative; `*` and `/` bind tighter than `+` and `-`.
- The unary `-` belongs to a number only: `-$(param p) s` and `--5` are refused, `5 - -3 s` is accepted.
- A unit continues over `*` or `/` only into another unit symbol not followed by `(`: in `5 m / 2` the unit is `m`, in `5 m / s` it is `m/s`, in `2 s * min(1 s, 3 s)` it is `s` (`min` is the minute and a function; since v0.3.58). An identifier after a number or a `$(param)`/`$(var)` that is not a unit symbol is refused, and so is any identifier after a `$(let)` (its entry carries the unit).
- A `$(param)` with one name reads the parameter on the node the key sits under; with a node word, on that contract node key, or on the fully qualified node when the word starts with `/`.
- A reference of another kind (`$(env …)`, `$(find …)`) is refused: an environment differs per host.
- A call (since v0.3.58) is an identifier followed by `(`: `max` or `min`, with two values or more separated by `,`; another name is refused, and so is a unit after the `)` (the call carries its values' unit). A `,` outside a call is refused. The call is a factor: `2 * max(a, b)` multiplies the call.
- A `$(var)` is written with exactly one space between its words, as stock `launch` reads a substitution's arguments: `$(var x)`, `$(var x @gate)`. `$(param)` and `$(let)` split their words at `uws`.

### 4.3 Static checks

Run as the value is parsed (`check_static`, `parse_lets`), so they are part of what the parser accepts:

- At a key whose dimension is not a count, every `$(param)` and `$(var)` has a unit, unless the expression, reading it as a dimensionless number, has the key's dimension (`$(param steps) / ($(param rate) Hz)` at a Time; v0.3.44). A count (`max`, `in`, `max_consecutive`) takes a plain number, and a predicate's constant takes either.
- A `$(let)` names an entry of `let:` written before the value; an entry of `let:` reads only the entries above it, never itself.
- In `let:`, every `$(param)` and `$(var)` has a unit, unless the entry, reading it as a dimensionless number, has a dimension (v0.3.44).

Dimensions and ranges are judged when the consumer evaluates the value against the launch tree, not here: `param-dimension` (`+`, `-` and the arguments of `max`/`min` need equal dimensions, the result must be the key's; an unknown argument makes a call unknown), `value-range` (a time not negative, a rate positive, a count whole and not negative, every value finite), `var-unset` (except in `topics.<t>.external.source_latency`, where an unset configuration makes the value unknown, since v0.3.57), `var-ambiguous`.

## 5. Which language reads a scalar

| Key or position | YAML form | Literal (no `$(`) | With `$(` |
|---|---|---|---|
| A duration (`max_latency`, `max_outage`, `ftti`, `period`, `settle`, …), scalar or a map's `duration` | string | 3.1 | 4, dimension Time |
| A rate (`rate`, `min_rate`, `max_rate`, a timer's `rate` or `rate.value`) | string | 3.2 | 4, dimension Frequency |
| A count (`max`, `in`, `max_consecutive`) | integer | YAML integer, fits u32 | 4, a count |
| `drop:` / `miss:` written as a string | string | 3.3 | refused by 3.3 |
| An entry of `let:` | string, real or integer | 4 | 4 |
| A predicate's constant | any scalar | 3.7 | 4, any dimension |
| `if:` / `unless:` | string | 3.5, then 3.6 | 3.5, then 3.6 |
| A QoS enum | string | 3.5's `qos-enum` | 3.5's `qos-enum` |
| Names, types, endpoint references | string | 3.5 | 3.5 |
| `rlm:` | string | 3.4 `grammar-header` | |
| A value of `use:` | string, real or integer | 3.4 `requirement` | |
| `early.decrease` | string | 6.5, any dimension, unit required | |
| A key an extension declares | scalar or map | 6.5, by the key's type | |

## 6. rlx

The extension language has its own lexer and parser (`rlx/src/chars.rs`, `lexer.rs`, `parser.rs`); this section extracts its grammar from them, and also from the summary in `rlx/src/lib.rs`, which it matches except for one detail corrected there (section 8). `parse_source` runs the character layer, the tokenizer, the parser and two tree refusals (`refuse.rs`: recursion among `fn`s, and a name a quantity would read as a unit); the type check (`typeck.rs`) is L3.

### 6.1 Character layer

A file is UTF-8, in NFC on every line, and contains anywhere, comments and strings included, no bidirectional control, no invisible character (zero-width space and joiners, byte-order mark, soft hyphen, variation selectors, tag characters), no CR and no control character other than LF and HT.

### 6.2 Tokens

```ebnf
whitespace   = " " | HT | LF ;                       (* any other space, ASCII or not, is refused *)
comment      = "--" , { char - LF } ;
STRING       = '"' , { ( char - ( '"' | "\" | LF ) ) | '\"' | "\\" } , '"' ;
NUMBER       = number ;     (* 2.1; finite *)
VERSION      = digits , "." , digits , "." , digits ;
IDENT        = ident-start , { ident-continue } ;   (* Constraint: not a keyword; one script; see below *)
ident-start  = ascii-letter | "_" | greek ;
ident-continue = ascii-letter | greek | digit | "_" | "'" | subscript ;
greek        = ? one of αβγδεζηθκμξπρστφχψωΓΔΘΛΞΦΨΩ ? ;
subscript    = ? U+2080-2089 | U+2090-209C | U+1D62-1D6A | U+2C7C ? ;
punct        = "(" | ")" | "[" | "]" | "," | ":" | ";" | "." | "=" | "==" | "!="
             | "<" | "<=" | ">" | ">=" | "+" | "-" | "*" | "/" | "^" | "->" ;
keyword      = "extension" | "requires" | "key" | "input" | "derive" | "check" | "report"
             | "fn" | "dimension" | "where" | "and" | "or" | "not" | "if" | "then" | "else"
             | "sum" | "over" | "in" | "worst_case" | "domain" | "increasing" | "decreasing"
             | "param" | "table" ;
```

- Maximal munch, with two lookaheads: a `.` joins a number only when a digit follows it (`5.` is `5` then `.`), and so does an `e` (`2e` is `2` then the identifier `e`); `1.0.0` is a VERSION, never a number and a path.
- An identifier's letters are all Latin or all Greek. A Greek or Cyrillic letter that looks Latin (`ο`, `а`), the reserved `λ`, `Π`, `Σ`, and every other non-ASCII letter (the micro sign `µ` among them) are refused.
- Unicode twins lex to their ASCII token: `→` `->`, `≤` `<=`, `≥` `>=`, `≠` `!=`, `·` `*`, `÷` `/`, `−` `-`, `∈` `in`, `Σ` `sum`, `√` the identifier `sqrt` (and must be followed directly by `(`), `²` and `³` the two tokens `^ 2` and `^ 3`.
- `magnitude` and `unit` are words only after `param <dim>` in a key type.

### 6.3 Items

```ebnf
file         = "extension" , path , VERSION , { item } ;
item         = "requires" , path , cmp , VERSION , { "," , cmp , VERSION }
             | "dimension" , IDENT , "=" , dim
             | "key" , path , ":" , keytype , [ "=" , expr ] , [ STRING ]
             | "input" , path , ":" , dim , [ "=" , expr ] , [ STRING ]
             | "derive" , path , ":" , dim , "=" , body
             | "check" , IDENT , ":" , body
             | "report" , IDENT , ":" , dim , "=" , expr , [ where ]
             | "fn" , IDENT , "(" , [ param , { "," , param } ] , ")" , "->" , dim , "=" , expr , [ where ] ;
keytype      = "param" , dim , [ "magnitude" ] , [ "unit" , unit ]
             | "table" , dim , "->" , dim
             | dim ;
param        = IDENT , ":" , dim ;
body         = expr , [ where ] , [ worst-case ] , [ domain ] ;
where        = "where" , IDENT , "=" , expr , { "and" , IDENT , "=" , expr } ;
worst-case   = "worst_case" , ":" , mono , { [ ";" ] , mono } ;
mono         = ( "increasing" | "decreasing" ) , "in" , path , { "," , path } ;
domain       = "domain" , ":" , constraint , { "," , constraint } ;
constraint   = path , "in" , interval | expr ;
interval     = ( "(" | "[" ) , expr , "," , expr , ( ")" | "]" ) ;
path         = IDENT , { "." , IDENT } ;
dim          = ( IDENT , [ pow ] | "1" , "/" , IDENT , [ pow ] ) , { ( "*" | "/" ) , IDENT , [ pow ] } ;
unit         = unit-symbol , [ pow ] , { ( "*" | "/" ) , unit-symbol , [ pow ] } ;
pow          = "^" , [ "-" ] , digits ;          (* Constraint: fits i32, and so does every exponent of the dimension it builds *)
cmp          = "<" | "<=" | ">" | ">=" | "==" | "!=" ;
```

Only the first item may be `extension`; the others come in any order. Within a `where`, an `and` followed by `IDENT "="` starts the next binding; any other `and` is the conjunction. The clauses of a body come in the order shown.

### 6.4 Expressions

```ebnf
expr         = or ;                                          (* Constraint: not followed by IDENT, NUMBER or "(" *)
or           = and , { "or" , and } ;
and          = not , { "and" , not } ;                       (* not when "and" IDENT "=" follows *)
not          = "not" , not | comparison ;
comparison   = additive , [ cmp , additive ] ;               (* does not chain *)
additive     = multiplicative , { ( "+" | "-" ) , multiplicative } ;
multiplicative = unary , { ( "*" | "/" ) , unary } ;
unary        = "-" , unary | implicit ;
implicit     = NUMBER , unit                                 (* a quantity: 30 km/h *)
             | NUMBER , "^" , exponent
             | NUMBER , power                                (* juxtaposition: 2 v0; power must start with IDENT or "(" *)
             | power ;
power        = postfix , [ "^" , exponent ] ;
exponent     = "-" , exponent | power ;
postfix      = path , [ "(" , [ expr , { "," , expr } ] , ")" ]
             | NUMBER
             | "(" , expr , ")"
             | "if" , expr , "then" , expr , "else" , expr
             | "sum" , "over" , IDENT , "in" , expr , ":" , expr ;
```

In `implicit`, an identifier after a NUMBER is a unit when it is a unit symbol not followed by `(` or `.` (`5 min(a, b)` is a juxtaposition), and the unit continues over `*` or `/` only into another such symbol (`2000 mm/s * T`: the unit is `mm/s`).

Precedence, lowest first:

| Level | Form | Associativity |
|---|---|---|
| 0 | `if … then … else …`, `sum over … in … : …` | the last operand extends right |
| 1 | `or` | left |
| 2 | `and` | left |
| 3 | `not` | prefix |
| 4 | `< <= > >= == !=` | none (does not chain) |
| 5 | `+ -` | left |
| 6 | `* /` | left |
| 7 | unary `-` | prefix |
| 8 | quantity, juxtaposition | |
| 9 | `^` | right; binds tighter than unary `-` on its left (`-a^2` is `-(a^2)`) |
| 10 | name, call, number, parentheses | |

### 6.5 Contract values read by rlx

`rlx/src/value.rs`. The text is trimmed of `uws`, then read with 6.1 to 6.4 as one expression, which must be this:

```ebnf
quantity-literal = ows , q , ows ;
q                = "-" , q | "(" , q , ")" | NUMBER , unit ;
```

- `quantity_literal` (`early.decrease`): `q`, of any dimension.
- `Env::parse_value`, for a key an extension declares: a plain key takes `q` of the key's dimension, or a bare `NUMBER` when that dimension is Scalar; a `param` key takes the name of the node parameter holding the value, `( ascii-letter | "_" ) , { ascii-letter | digit | "_" | "." }`; a `table` key takes a YAML mapping whose keys and values are each `q` of the table's two dimensions, keys strictly increasing.

## 7. Disagreements

Each entry is a register entry for contract-semantics.md section 5.3, an observation the lexical grammar cannot decide, because it is about range (L3) or about which of two languages is meant. A disagreement the parser fixes moves to the lists below, and its case in the fuzzers passes as conforming. An open one is a row of a table here: `#`, language, failing input, what the code reads, what the grammar says.

No disagreement is open.

### Decided in v0.3.39

Two disagreements needed a decision rather than a fix; both were decided on 2026-12-10.

- **D6, all quantities (2).** Four number grammars and three unit sets: `1e3ms` was refused where `1e3Hz` was read, `.5 m` was refused by rlx where `.5 ms` was read, `µs` was read only by the duration literal, a power `^2.0` was read in a value expression and refused by rlx, and a duration accepted a no-break space where a rate refused it. Now one number (2.1, the YAML 1.2 core float without its sign), one unit table (2.2, UCUM's ASCII spellings, so the micro sign is refused naming `u`; a duration takes `min` and `h` too), one literal form (2.3, with an optional ASCII space), and whole-number powers everywhere.
- **D10, launch-configuration names (3.5).** A value expression's name took `.` and not `-`, a QoS enum's took `-` and not `.`, and string substitution took anything but `)`, trimmed. Now one `config-name`, stock `launch`'s argument less whitespace, after exactly `$(var `, in every position.

### Fixed in v0.3.38

Found by the F1 fuzzers and fixed in the parser; the fuzzers' cases for them now pass as conforming.

- **D1, rate literal (3.2).** `parse_rate_literal` panicked on a non-ASCII character just before the unit (`5` and `Hz` with a no-break space between, `5µHz`): it sliced at the byte after the last non-letter, inside a two-byte character. A non-ASCII character inside a rate is now refused, naming it.
- **D2, rate literal (3.2).** Rust's float syntax let `inf Hz`, `NaN kHz` and `infinity Hz` through as infinite or NaN rates, and `1e999 Hz` overflowed to infinity. A rate that is not finite is refused.
- **D3, grammar header (3.4).** `rlm: v+1.2.3` read as 1.2.3, since `parse::<u64>` takes a leading `+`. Each part is now digits only, as `use:` already required.
- **D4, value expression (4.2).** `5 m^3000000000` was cast with `as i32` to a power of 2147483647, and `5 m^2147483647*m` overflowed a dimension exponent in `Dim::times` (a panic in debug builds, a wrap in release). A power past 2147483647 and a unit whose dimension exponent does not fit are refused, and so is a `*` or `/` whose result does not fit.
- **D5, rlx (6.2 to 6.5).** `5 Wh^2147483647` overflowed in `Dim::powi`. The parser refuses a unit whose dimension exponent does not fit, the type checker a dimension product or a power with an integer exponent that does not, and `Dim` has checked forms (`checked_times`, `checked_per`, `checked_powi`); its plain operations saturate, so a stray one cannot panic.
- **D7, duration and rate literals (3.1, 3.2).** `max_latency: -5ms`, `rate: -5Hz` and `rate: 0Hz` were read as literals, while the same values read through a reference were `value-range`. A literal at a duration key or a rate key now goes through the reference path's range check (`values::out_of_range`) as it is read, and is refused with the same `value-range` reason; the separate positivity checks of a timer's and an arrival curve's `rate` are gone, since that check covers them.
- **D8, ratio (3.3).** `drop: 5 / 3` and `miss: 5 / 3` were read, while `{ max: 5, in: 3 }` was refused. The shorthand is refused with the map form's message.
- **D9, conditions (3.6).** The `satisfiability` rule translated conditions with a parser of its own: it split at a top-level ` and ` before ` or `, so `$(var a) == on or $(var b) == on and $(var c) == on` read as `(a or b) and c` where `cond::evaluate` reads `a or (b and c)`; it needed spaces around `==` and `!=`, had no parentheses, and called a literal outside an argument's values an invalid reference. It now uses `cond::parse`, the evaluator's parser, and a literal no value can equal is a false comparison, as it is when evaluated.

## 8. Corrections made with this document

- contract-semantics.md section 3: the draft EBNF replaced by a summary that matches the code and points here. The draft's `unit-atom = letter+ [ "^" digit+ ]` admitted any word as a unit and no negative power; its `ref-value` had no `$(param <node> <name>)` or `$(var <name> @<node>)`; its `condition = reference | "true" | "false"` was not the language `cond.rs` reads (section 3.6); and predicates are not grouped by `all_of` / `of` (those group capabilities), and `guard.holds` names a capability, not a predicate.
- `rlx/src/lib.rs`: the grammar summary wrote `dim = (IDENT [pow] | "1") …`; the parser accepts `1` only as `1 / <dim>` (`dim_product`), which the summary now says.

## 9. Conformance

Two test files, deterministic (a fixed seed per language), about 0.2 s and 0.8 s in a debug build.

`types/tests/lexical_fuzz.rs`, sections 2 to 5. For each of the duration literal, rate literal, ratio, grammar header, version requirement, `$(var)` substitution, conditions, predicate leaves and value expressions:

- a generator walks the EBNF and produces valid strings with the value or structure they must have (a condition's truth value; a value expression's tree, units with their dimension and scale);
- a reference recognizer written from the EBNF classifies any string;
- each valid string is mutated (one to three insertions, deletions, replacements, swaps or duplicated spans, over an alphabet chosen for that language's edges, non-ASCII spaces and the micro sign included), and the real parser must accept exactly what the recognizer accepts, with the same value.

The rate literal and the predicate leaves go through `parse_manifest_str`, since their parsers are private. A fixed `routing` test checks section 5's literal-or-expression rule and the static checks of 4.3 through the real parser.

`rlx/tests/lexical_fuzz.rs`, section 6:

- expressions: a generator walks 6.4, renders each tree with the fewest parentheses the precedence table allows (Unicode twins, tabs and newlines at random), and the parser must return the tree's s-expression;
- files: a generator walks 6.3 (comments and strings included) and `parse_source` must return the items in order;
- near-misses the grammar refuses, each built from a valid string: a required token removed (a version, `:`, `=`, `->`, `then`), a second header, clauses out of order, an item word that is none, a reserved word as a name, a lone `1` as a dimension, a chained comparison, an unterminated string, a name or number after a complete expression, `√` without `(`, a version or `5.` where a number belongs, a refused character (6.1) inserted anywhere, and an ASCII character with no meaning inserted outside strings and comments;
- random edits of every valid string, which must not panic;
- the contract quantity literal (6.5) with a reference recognizer, as in the types crate.

Not fuzzed: the names of 3.8, and the `table` and `param` forms of 6.5 (their unit tests are in `rlx/src/value.rs`).
