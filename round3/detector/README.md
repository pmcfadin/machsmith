# machsmith-detector: static half

The static half of the detector for the rule `default-siphash-on-hot-map`
(`docs/rules/default-siphash-on-hot-map.md`, spec section 9). Given a Rust source tree it lists

- every `std::collections::HashMap` / `HashSet` that uses the default hasher (`RandomState`), and
- every call to `get`, `contains_key`, `insert`, `entry` (maps) or `get`, `contains`, `insert`
  (sets) on one, as `file:line`.

It is a `syn` parser plus a small resolver. It does not run the compiler, cargo or any model. There
is no allowlist and no name of any project, file, type or function in the code. Same input, same
output: two runs on one tree are byte-identical (tested).

The hot half (joining sites with a profile) is Task 4 and is not here.

## Run

```sh
. round3/env.sh
r3_require_unlocked
(cd round3/detector && nice -n 10 msx_cargo r3-detector build --release --offline -j 8)
cd <tree>            # give the root as a relative path: it is echoed in the output
$MSX_WORK/target/r3-detector/release/machsmith-detector . --package cqlite-core --out /path/out.json
```

`machsmith-detector <root> [--package NAME]... [--out FILE]`. Without `--out` the document goes to
stdout. `--package` (repeatable, `[package] name` as in the manifest) limits what is *reported*; the
whole tree is always read, so a site in one crate can resolve to a map declared in another. Exit
code 1 on an error (unknown package, unreadable root), 2 on bad usage.

Tests: `(cd round3/detector && nice -n 10 msx_cargo r3-detector test --offline -j 8)`.

`MACHSMITH_DETECTOR_DEBUG=1` prints to stderr the calls that are counted in
`access_calls_unresolved_not_listed` (below). It does not change the document.

## What is reported as a map

A declaration is one written occurrence of a default-hasher map type, or one constructor call bound
by `let`. Its id is `file:line:column` of that occurrence.

A type path is a default-hasher map when it resolves (below) to `std::collections::HashMap`,
`std::collections::hash_map::HashMap`, `std::collections::HashSet` or
`std::collections::hash_set::HashSet`, and

- it has no hasher argument (`HashMap<K, V>`, `HashSet<T>`, or no arguments): `hasher: "default"`;
- or its hasher argument resolves to std's `RandomState`: `hasher: "std-random-state-explicit"`
  (the same SipHash hasher, spelled out).

Any other hasher argument (`BuildHasherDefault<…>`, `FxBuildHasher`, …) is not reported. Types that
do not resolve to the four std paths are not reported: `FxHashMap`, `AHashMap`, `hashbrown::HashMap`,
`IndexMap`, `DashMap`, `BTreeMap`.

`kind` is where the type is written: `field` (struct, enum variant, union), `param`, `return`,
`local` (a `let` annotation), `static`, `const`, `type_alias` (the alias definition), `other` (any
other place: a turbofish, an impl header, a bound, an associated type). A map nested in another type
(`Arc<RwLock<HashMap<…>>>`, `Vec<HashMap<…>>`, a map as a map's value) is its own declaration with
the kind and name of the declaration it is written in.

A use of a type alias whose expansion contains a default-hasher map is a declaration at the place
of use, with `via_alias` set. Its key type is the alias's key as written; if that is one of the
alias's own parameters, the argument written at the use.

Constructor calls: `HashMap::new()`, `with_capacity(…)`, `from(…)`, `default()`, `from_iter(…)` on a
path that is a default-hasher map (also through an alias or rename). A call bound by an unannotated
`let` (directly, or inside `Arc::new(…)`, `Mutex::new(…)`, `Some(…)` and the like) is a `local`
declaration with `evidence: "constructor:<fn>"`. `new`, `with_capacity` and `from` exist only for
`RandomState`, so `hasher` is `"default"`. `default()` and `from_iter()` written without type
arguments take their hasher from inference, which this tool cannot see: `hasher: "inferred"`.
`.collect::<HashMap<…>>()` bound by `let` is a `local` at the turbofish type. A constructor call
that is not let-bound (a struct literal field, a tail expression, an argument) is not a declaration
of its own, since the field, return type or parameter it flows into is; it is counted in
`counts.constructor_calls`. `with_hasher` and `with_capacity_and_hasher` are never reported.

`key_type` is the first type argument as written in the source, or `"unknown"` (no argument, or
`_`).

## Resolution method

1. **Files and modules.** Every `.rs` file under the root, except hidden directories, `target`
   beside a `Cargo.toml` and directories holding `CACHEDIR.TAG`. Symlinks are not followed. A file
   belongs to the nearest enclosing package (`[package] name`, read with a line scan). Its module
   path comes from its location: `src/lib.rs` and `src/main.rs` are the crate root, `src/a/b.rs` is
   `crate::a::b`; files under `tests/`, `benches/`, `examples/`, `src/bin/` are roots named
   `stem[test]`, `stem[bench]`, `stem[example]`, `stem[bin]`. A top-level `#[path = "…"] mod x;`
   moves the named file to that module.
2. **Names.** Per module: its items, its `use` names (renames, groups, `self`, uses written inside
   function bodies) and its glob imports. A path is resolved through `crate` / `self` / `super`,
   items, `use` chains and re-exports, globs of scanned modules, and crate names of scanned
   packages. A glob of `std::collections` provides `HashMap` and `HashSet`. A name nothing explains
   is external and keeps its written path.
3. **Receiver types.** For each access call the receiver expression is typed with a small model:
   - variables: parameters, `let` (annotation, else the initializer), `if let` / `while let` /
     `match` / `let else` patterns (`Some(x)`, `Ok(x)`, struct patterns, `&x`), `for` over a
     sequence, closure parameters with a written type. Every other binding shadows as unknown;
   - `self`, `Self`, struct fields (by the struct's definition in the scanned tree), statics and
     consts, calls to functions and methods of the scanned tree (their written return type),
     `Deref` impls with a written `Target`;
   - wrappers, by the last segment of the resolved name: `&`, `Box`, `Arc`, `Rc`, `Cow`, `Pin`,
     `Lazy`, `LazyLock`, `LazyCell`, lock guards and `Ref`/`RefMut` (transparent); `Option`,
     `Result` (`unwrap`, `expect`, `?`, `as_ref`, `get_or_insert_with`, …); `Mutex`, `RwLock`,
     `RefCell` (`lock`, `read`, `write`, `borrow`, `borrow_mut`, … then `unwrap` / `expect` /
     `.await` / `?`); `OnceLock`, `OnceCell` (`get`, `get_or_init`); `Vec`, `VecDeque`, slices,
     arrays (index, `get`, `first`, `iter`, …);
   - a map's value: `get`, `get_mut`, `remove`, `entry(..).or_default()` and friends, `[k]`,
     `values()`;
   - generic type aliases with their arguments substituted (`type Result<T> = …`);
   - `match` and `if`/`else` used as a value: the first branch that resolves; a block that is one
     expression.
4. **Classification of each access call** (`get`, `contains_key`, `contains`, `insert`, `entry`):
   - the receiver is a reported map and the method exists on it: a **site**, attributed to the
     declaration the type came from (the field, the parameter, the function's return type, the
     local, the static);
   - the receiver resolved to something else (a `Vec`, an `Option`, a struct of the tree with its
     own method of that name, an external type, a non-default-hasher map):
     `counts.access_calls_resolved_to_other_types`;
   - the receiver did not resolve: `unattributed` if the rule below holds, else
     `counts.access_calls_unresolved_not_listed`.

   `access_calls = sites + unattributed + access_calls_resolved_to_other_types +
   access_calls_unresolved_not_listed` always holds (tested), so no call is dropped without a count.

Arguments of a function-like macro call are scanned when the whole argument list parses as
expressions separated by `,` or by `;` (`assert!`, `println!`, `vec!`, `format!`, …);
`counts.macro_calls_scanned`. Sites found there carry `in_macro`.

## The `unattributed` rule, exactly

A call goes to `unattributed` when all of these hold:

1. its method is one of `get`, `contains_key`, `contains`, `insert`, `entry`;
2. its receiver's type did not resolve (unknown, not "resolved to something else");
3. the receiver has a **terminal name**: strip, repeatedly, parentheses, a leading `&` / `&mut` /
   `*`, a trailing `?` or `.await`, and a trailing call to one of `lock`, `read`, `write`,
   `try_lock`, `try_read`, `try_write`, `blocking_lock`, `blocking_read`, `blocking_write`,
   `borrow`, `borrow_mut`, `unwrap`, `expect`, `as_ref`, `as_mut`, `clone`, `deref`, `deref_mut`,
   `get_mut`. What remains must be a named field access (`a.b.name`: the name is `name`) or a
   single identifier other than `self`. Tuple fields (`.0`) and anything else have no name;
4. that name equals the name of a reported declaration of kind `field`, `local`, `param`, `static`
   or `const` **in the same package** (the bare field or variable name, `_` excluded). The match is
   on the name only: method, map kind and module are not compared.

The record carries `matched_name` and `candidates` (the ids of every declaration with that name in
the package). Nothing else decides membership. A call that fails 3 or 4 is counted in
`access_calls_unresolved_not_listed` and can be listed with `MACHSMITH_DETECTOR_DEBUG=1`.

## Known blind spots

Misses (a real default-hasher map or access that is in neither list):

- **Macros.** Code produced by a macro expansion (`macro_rules!` bodies, derive and attribute
  macros) is never seen. Macro calls whose arguments are not a plain expression list
  (`tokio::select!`, `lazy_static!`, `thread_local!`, `matches!` with some patterns) are skipped
  whole, including map declarations inside them: `counts.macro_calls_not_scanned`.
- **Unresolved receivers whose name matches no reported map** (closure parameters, tuple
  destructuring, iterator adaptor results, trait objects, generic parameters, values from external
  crates): counted only. The largest class on CQLite; mostly `str::contains` and `Vec::get`, but it
  holds real map accesses too.
- **Other ways to hash:** `map[&k]`, `get_mut`, `remove`, `get_or_insert_with`, `extend`,
  `get_key_value`, `retain`, UFCS (`HashMap::get(&m, k)`), and `VacantEntry::insert` are outside
  the rule's method set and are not reported. Construction by `collect()` / `extend()` hashes every
  element and is not a site.
- **Maps reached only through things this tool does not model:** struct generic parameters
  (`Wrapper<HashMap<…>>` with field `inner: T`), trait associated types, `impl Trait` returns,
  aliases and types defined outside the scanned tree (a dependency's `type Map = HashMap<…>`),
  `HashMap::default()` flowing into an unannotated place.
- Files that fail to parse (`counts.files_unparsed`, listed) and `#[path]` on inline-nested modules.

False positives (reported, but not a default-hasher access at run time):

- **`cfg` is ignored.** Every branch is read; code under a disabled feature or another target is
  reported. `cfg_test` marks `#[cfg(test)]` modules and `#[test]` functions; `target` says `src`,
  `tests`, `benches`, `examples`, `build` or `other`. `counts.*_production` is `target == "src"`
  and not `cfg_test`.
- **`hasher: "inferred"`** declarations may be non-default maps.
- **Name-based wrappers.** A type from outside the tree named `Mutex`, `Arc`, `Option`, … is
  assumed to behave like std's. A user method named like a wrapper's (`unwrap`, `read`, …) on an
  unresolved type is not checked.
- **Shadowed names and first-match rules.** One `use` name per module (the first written, even when
  two are under different `cfg`s); method lookup is by type and name without trait or arity checks;
  a `use` inside one function body is visible to its whole module.
- `unattributed` is name matching: most entries with common names (`values`, `row`, `m`) are not
  map accesses. It must be reported as its own number, never added to `sites`.
- Dead code and never-called functions are sites like any other; only the profile join says what
  is hot.

The tool was developed against the fixtures and CQLite at `7f9abe36` only. Four resolver features
(alias argument substitution, renamed wrapper imports, `match`/`if` as a value, `#[path]` modules)
were added after looking at what stayed unresolved on CQLite. Its numbers on any other tree are
untuned.

## Output

One JSON document, keys sorted, two-space indent, trailing newline. No timestamps, no absolute
paths. `maps`, `sites` and `unattributed` are sorted by (`file`, `line`, `column`).

| key | content |
|---|---|
| `tool_version` | `machsmith-detector <version>` |
| `root` | the root argument as given |
| `maps` | declarations |
| `sites` | attributed access calls |
| `unattributed` | access calls matching the rule above |
| `counts` | totals |

`maps[]`: `id` (`file:line:column`), `file` (relative to the root), `line`, `column` (1-based,
characters), `kind`, `name` (`Struct::field`, the variable, or the function for `return`), `path`
(module path of the declaration), `collection` (`HashMap` / `HashSet`), `key_type`, `hasher`,
`type` (the type or constructor call as written), `via_alias` (alias path or null), `evidence`
(`type` or `constructor:<fn>`), `package`, `target`, `cfg_test`, `site_count` (sites in this
document attributed to it).

`sites[]`: `file`, `line`, `column` (of the method name), `expr_line` (first line of the receiver
expression), `method`, `receiver` (source text, line breaks removed), `function` (path of the
enclosing function: module path, then the impl's type or the trait, then the function names),
`function_name` (innermost function, or null outside one), `self_type` (canonical path of the impl's
type when it is defined in the tree, else as written, else null), `impl_trait` (trait as written, or
null), `in_closure`, `in_macro` (macro name or null), `package`, `target`, `cfg_test`, `collection`,
`key_type`, `hasher`, and `map`: `{id, name, path, kind, file, line}` of the declaration.

`unattributed[]`: the same call fields (through `cfg_test`), plus `matched_name` and `candidates`.

`counts`: `packages`, `files_scanned`, `files_unparsed`, `maps`, `maps_by_kind`,
`maps_by_collection`, `maps_by_hasher`, `maps_production`, `maps_with_sites`, `sites`,
`sites_by_method`, `sites_production`, `unattributed`, `unattributed_by_method`,
`unattributed_production`, `access_calls`, `access_calls_resolved_to_other_types`,
`access_calls_unresolved_not_listed`, `constructor_calls`, `macro_calls_scanned`,
`macro_calls_not_scanned`, `macro_definitions`.

With `--package`, a site may point to a map declared in a package that is not reported; its `map`
object is complete, but there is no matching entry in `maps`.

## What a join with a profile needs (Task 4)

- **`file` + `line`.** `line` is the line of the method name, which is where rustc puts the call's
  debug location for a multi-line chain; `expr_line` is where the expression starts. Paths are
  relative to the scan root, so the profile's source paths must be made relative to the same root
  (a workspace root gives `cqlite-core/src/…`). Inlined frames of `HashMap::get`, the hashbrown
  probe and SipHash carry *std's* file and line; the site is their caller frame in the inline
  chain.
- **`function`, `function_name`, `self_type`, `impl_trait`.** `function` is built from the module
  the impl is written in, not from a symbol. A demangled symbol can differ: trait impls appear as
  `<Type as Trait>::method`, generic instances carry type arguments, closures add `{{closure}}`
  (`in_closure` is true for those), async functions add a closure frame, and the crate segment for
  non-lib targets is written here as `stem[test]` and the like. Match on file and line first and
  use the function name as a check.
- Several sites can share a line (`a.get(k)?.get(j)`): `column` separates them here, and the
  profile usually cannot.
- A site in a macro argument (`in_macro`) has the line of the argument, which matches debug info
  for ordinary `macro_rules` expression arguments.
