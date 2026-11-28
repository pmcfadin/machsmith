# machsmith-detector: static half

The static half of the detector for the rule `default-siphash-on-hot-map`
(`docs/rules/default-siphash-on-hot-map.md`, spec section 9). Given a Rust source tree it lists

- every `std::collections::HashMap` / `HashSet` that uses the default hasher (`RandomState`), and
- every call to `get`, `contains_key`, `insert`, `entry` (maps) or `get`, `contains`, `insert`
  (sets) on one, as `file:line`.

It is a `syn` parser plus a small resolver. It does not run the compiler, cargo or any model. There
is no allowlist and no name of any project, file, type or function in the code. Same input, same
output: two runs on one tree are byte-identical (tested).

The hot half (joining the sites with perf profiles) is `hotjoin/`; both halves run as one command,
`scan.sh`. See "Hot half" at the end of this file.

## Run

`msx_cargo` is a shell function, so it runs inside the `bash -c` that `nice` starts:

```sh
cd /home/dev/projects/machsmith
. round3/env.sh && r3_require_unlocked
nice -n 10 bash -c '. round3/env.sh; cd round3/detector && msx_cargo r3-detector build --release -j 6 --offline'
cd <tree>            # give the root as a relative path: it is echoed in the output
/home/dev/projects/machsmith/work/target/r3-detector/release/machsmith-detector . --package cqlite-core --out /path/out.json
```

`machsmith-detector <root> [--package NAME]... [--out FILE]`. Without `--out` the document goes to
stdout. `--package` (repeatable, `[package] name` as in the manifest) limits what is *reported*; the
whole tree is always read, so a site in one crate can resolve to a map declared in another. Exit
code 1 on an error (unknown package, unreadable root), 2 on bad usage.

Tests:

```sh
nice -n 10 bash -c '. round3/env.sh; cd round3/detector && msx_cargo r3-detector test -j 6 --offline'
```

## What is reported as a map

A declaration is one written occurrence of a default-hasher map type, or one constructor call bound
by `let`. Its id is `file:line:column` of that occurrence.

A type path is a default-hasher map when it resolves (below) to `std::collections::HashMap`,
`std::collections::hash_map::HashMap`, `std::collections::HashSet` or
`std::collections::hash_set::HashSet`, and

- it has no hasher argument (`HashMap<K, V>`, `HashSet<T>`, or no arguments): `hasher: "default"`;
- or its hasher argument resolves to std's `RandomState`: `hasher: "std-random-state-explicit"`
  (the same SipHash hasher, spelled out);
- or its hasher argument is a generic parameter of the enclosing struct or alias
  (`hasher: "default-via-type-param"`), in one of two cases. The parameter defaults to
  `RandomState` (`struct Cache<K, V, S = RandomState> { map: HashMap<K, V, S> }`,
  `type Gen<K, V, S = RandomState> = HashMap<K, V, S>`): the field or alias is reported, and so is
  each use of the alias that leaves the parameter out. Or an alias is used with `RandomState`
  written for the parameter (`Bare<u8, u8, RandomState>`): that use is reported. A use that writes
  another hasher for the parameter (`Gen<u8, u8, Fx>`, a field reached through `Cache<u8, u8, Fx>`)
  is not reported. Inside code that is generic over the parameter (`impl<K, V, S> Cache<K, V, S>`)
  accesses are sites of the reported field.

When the name has several imports and only some of them are std's map
(`#[cfg(feature = "std")] use std::collections::HashMap;` beside
`#[cfg(not(feature = "std"))] use hashbrown::HashMap;`), the detector cannot tell which is compiled.
The map is reported with `hasher: "cfg-ambiguous"`, whatever the order of the imports. Each
`hasher` value has its own count in `counts.maps_by_hasher`.

Any other hasher argument (`BuildHasherDefault<…>`, `FxBuildHasher`, …) is not reported. Types that
do not resolve to the four std paths are not reported: `FxHashMap`, `AHashMap`, `hashbrown::HashMap`,
`IndexMap`, `DashMap`, `BTreeMap`.

`kind` is where the type is written: `field` (struct, enum variant, union), `param`, `return`,
`local` (a `let` annotation, or a constructor call bound to a variable), `static`, `const`,
`type_alias` (the alias definition), `other` (a type written in any other place: a turbofish, an
impl header, a bound, an associated type), `expression` (a constructor call that is the receiver of
a site without being bound to a variable first, as in `HashMap::new().insert(k, v)`; it has
`evidence: "constructor:<fn>"` and its `name` is the enclosing function). A map nested in another type
(`Arc<RwLock<HashMap<…>>>`, `Vec<HashMap<…>>`, a map as a map's value) is its own declaration with
the kind and name of the declaration it is written in.

A use of a type alias whose expansion contains a default-hasher map is a declaration at the place
of use, with `via_alias` set. Its key type is the alias's key as written; if that is one of the
alias's own parameters, the argument written at the use.

Constructor calls: `HashMap::new()`, `with_capacity(…)`, `from(…)`, `default()`, `from_iter(…)` on a
path that is a default-hasher map (also through an alias or rename, and in the qualified form
`<HashMap<K, V>>::new()`). A call bound by an unannotated `let` (directly, or inside `Arc::new(…)`,
`Mutex::new(…)`, `Some(…)` and the like), or assigned to a variable declared without a type and
without an initializer (`let m; m = HashMap::new();`), is a `local` declaration with
`evidence: "constructor:<fn>"`. `new`, `with_capacity` and `from` exist only for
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
2. **Names.** Per module: its items, its `use` names (renames, groups, `self`) and its glob
   imports. A path is resolved through `crate` / `self` / `super`, items, `use` chains and
   re-exports, globs of scanned modules and enums, and crate names of scanned packages. A glob of
   `std::collections` provides `HashMap` and `HashSet`. A name nothing explains is external and
   keeps its written path. A function body that contains `use` declarations or items (a struct, an
   alias, a nested function) is a scope of its own: those names are visible in that body only, hide
   the module's names there, and everything else falls through to the enclosing body or module. A
   name imported from several targets (`cfg`-switched) keeps all of them; the first written is used
   for everything except the std-map test above, which looks at all.
3. **Receiver types.** For each access call the receiver expression is typed with a small model:
   - variables: parameters, `let` (annotation, else the initializer, else the first assignment
     with a known type), `if let` / `while let` / `match` / `let else` patterns (`Some(x)`,
     `Ok(x)`, struct patterns, enum variant patterns `En::A { m }` and `En::B(m)`, tuple struct
     patterns, tuple patterns, `&x`), `for` over a sequence, closure parameters with a written
     type. Every other binding shadows as unknown;
   - `self`, `Self`, struct fields by the struct's definition in the scanned tree (named and
     positional, with the struct's generic parameters bound to the arguments written where the
     struct is used), tuple elements (`x.0`), statics and consts, calls to functions and methods of
     the scanned tree (their written return type), `Deref` impls with a written `Target`;
   - keyed maps that are not default-hasher std maps, by resolved name: `BTreeMap`, `IndexMap`,
     `FxIndexMap`, `FxHashMap`, `AHashMap`, `DashMap`, any non-std `HashMap`, and a std map with
     another hasher. Their own accesses are counted as resolved to another type; their value type
     is followed (`get`, `get_mut`, `remove`, `entry(..).or_default()`, `[k]`, `values()`), so a
     default-hasher set inside a `BTreeMap` is reached;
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
   - the receiver did not resolve: `unattributed` if the rule below holds, else `unresolved`.
     Both are lists of full call records.

   `access_calls = sites + unattributed + unresolved + access_calls_resolved_to_other_types` always
   holds, also under `--package` (tested). Three of the four terms are lists in the document; only
   calls resolved to another type are a bare count. That count is not guaranteed free of real
   default-hasher accesses: see "Known blind spots".

Arguments of a function-like macro call are scanned when the whole argument list parses as
expressions separated by `,` or by `;` (`assert!`, `println!`, `vec!`, `format!`, …);
`counts.macro_calls_scanned`. Sites found there carry `in_macro`.

## The `unattributed` rule, exactly

A call goes to `unattributed` when all of these hold:

1. its method is one of `get`, `contains_key`, `contains`, `insert`, `entry`;
2. its receiver's type did not resolve. That is either "unknown" (some step of the expression
   could not be typed), or a struct or enum of the scanned tree that has no method of that name in
   any of its impls and no `Deref` impl with a written `Target` (the method then comes from a
   trait, a macro, or a `Deref` this tool does not see). A receiver that resolved to anything else
   (a `Vec`, an `Option`, a `BTreeMap`, an external type, a tree type that has the method) is never
   unattributed, whatever its name;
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
the package). Nothing else decides membership. A call that meets 1 and 2 but fails 3 or 4 goes to
`unresolved`, with the same call fields and no name-match fields.
`counts.access_calls_unresolved_not_listed` is kept and always equals `counts.unresolved`.

## Known blind spots

Misses (a real default-hasher map or access that is in neither list):

- **Macros.** Code produced by a macro expansion (`macro_rules!` bodies, derive and attribute
  macros) is never seen. Macro calls whose arguments are not a plain expression list
  (`tokio::select!`, `lazy_static!`, `thread_local!`, `matches!` with some patterns) are skipped
  whole, including map declarations inside them: `counts.macro_calls_not_scanned`.
- **Unresolved receivers** (closure parameters without a written type, iterator adaptor results,
  trait objects, generic parameters, values returned by external crates): they are in
  `unattributed` or `unresolved`, not in `sites`. On CQLite these are mostly `str::contains` and
  `Vec::get`, but they hold real map accesses too.
- **"Resolved to other types" can hide real default-hasher accesses.** That bucket is a count, not
  a list. The known classes: a type alias or newtype defined outside the scanned tree that is a std
  default-hasher map (`use dep::Registry;` is taken for an external non-map type); a struct with a
  hasher parameter that has no `RandomState` default, used with `RandomState`
  (`struct C<K, V, S> { m: HashMap<K, V, S> }` as `C<u8, u8, RandomState>`: neither the field nor
  its accesses are reported); a hasher argument that is an alias of `RandomState`
  (`type S = RandomState; HashMap<K, V, S>`); an external type with a wrapper's or map's name
  (`Option`, `Vec`, `BTreeMap`, …) that behaves differently; a tree struct that has its own method
  of the access name and also derefs to a map.
- **`cfg`-switched definitions other than `use`.** Two `type Map = …` aliases, two glob imports or
  two struct definitions under opposite `cfg`s: the first written wins, without a flag. Only
  `use` names get `cfg-ambiguous`.
- **A map inside a generic type this tool does not model** (`ArcSwap<HashMap<…>>`,
  `Wrapper<HashMap<…>>` from another crate): the declaration is reported, but an access through
  the wrapper is `unattributed` or `unresolved`.
- **Scopes not modelled:** a `mod` written inside a function body; `use` or items inside the
  initializer of a `static` or `const`.
- **Other ways to hash:** `map[&k]`, `get_mut`, `remove`, `get_or_insert_with`, `extend`,
  `get_key_value`, `retain`, UFCS (`HashMap::get(&m, k)`), and `VacantEntry::insert` are outside
  the rule's method set and are not reported. Construction by `collect()` / `extend()` hashes every
  element and is not a site.
- **Maps reached only through things this tool does not model:** enum generic parameters, trait
  associated types, `impl Trait` returns, generic parameters of functions and methods (a method's
  return type that mentions the impl's parameters is unknown), aliases and types defined outside
  the scanned tree, `HashMap::default()` flowing into an unannotated place.
- Files that fail to parse (`counts.files_unparsed`, listed) and `#[path]` on inline-nested modules.

False positives (reported, but not a default-hasher access at run time):

- **`cfg` is ignored.** Every branch is read; code under a disabled feature or another target is
  reported. `cfg_test` marks `#[cfg(test)]` modules and `#[test]` functions; `target` says `src`,
  `tests`, `benches`, `examples`, `build` or `other`. `counts.*_production` is `target == "src"`
  and not `cfg_test`.
- **`hasher: "inferred"`** declarations may be non-default maps. **`hasher: "cfg-ambiguous"`**
  declarations are non-default maps in the builds that select the other import.
- **`default-via-type-param` in an impl for one instantiation.** `self` carries no type arguments,
  so inside `impl Cache<u8, u8, Fx> { … }` an access to `self.map` is reported although that impl
  never uses `RandomState`.
- **Name-based wrappers.** A type from outside the tree named `Mutex`, `Arc`, `Option`, … is
  assumed to behave like std's. A user method named like a wrapper's (`unwrap`, `read`, …) on an
  unresolved type is not checked.
- **First-match rules.** Method lookup is by type and name without trait or arity checks; a `use`
  or item in a nested block is visible in the whole function body, not only in that block.
- `unattributed` is name matching: most entries with common names (`values`, `row`, `m`) are not
  map accesses. It must be reported as its own number, never added to `sites`.
- Dead code and never-called functions are sites like any other; only the profile join says what
  is hot.

The tool was developed against the fixtures and CQLite at `7f9abe36` only. Four resolver features
(alias argument substitution, renamed wrapper imports, `match`/`if` as a value, `#[path]` modules)
were added after looking at what stayed unresolved on CQLite. The review fixes that followed
(function-body scopes, `cfg`-switched imports, hasher type parameters, enum payloads and tuples,
maps of other kinds, late-initialised locals, the `unresolved` list) were driven by synthetic
fixtures only. Its numbers on any other tree are untuned.

## Output

One JSON document, keys sorted, two-space indent, trailing newline. No timestamps, no absolute
paths. `maps`, `sites`, `unattributed` and `unresolved` are sorted by (`file`, `line`, `column`),
`file` in plain order of the relative path (`a.rs` before `a/b.rs`).

| key | content |
|---|---|
| `tool_version` | `machsmith-detector <version>` |
| `root` | the root argument as given |
| `maps` | declarations |
| `sites` | attributed access calls |
| `unattributed` | access calls matching the rule above |
| `unresolved` | access calls with an unresolved receiver that do not match it |
| `functions` | every function with at least one access call, with its counts |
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

`unresolved[]`: the same call fields (through `cfg_test`), nothing else.

`functions[]`, sorted by (`function`, `self_type`): `function`, `self_type`, `function_name`,
`package`, and the number of access calls written in it: `access_calls` (all of them), `sites`,
`unattributed`, `unresolved`, `resolved_to_other_types`. The counts sum to the totals in `counts`
(tested). The hot join uses it to know that a function has no access call besides a given site.

`counts`: `packages`, `files_scanned`, `files_unparsed`, `maps`, `maps_by_kind`,
`maps_by_collection`, `maps_by_hasher`, `maps_production`, `maps_with_sites`, `sites`,
`sites_by_method`, `sites_production`, `unattributed`, `unattributed_by_method`,
`unattributed_production`, `unresolved`, `unresolved_by_method`, `unresolved_production`,
`access_calls`, `access_calls_resolved_to_other_types`, `access_calls_unresolved_not_listed` (equal
to `unresolved`), `constructor_calls`, `macro_calls_scanned`,
`macro_calls_not_scanned`, `macro_definitions`.

With `--package`, a site may point to a map declared in a package that is not reported; its `map`
object is complete, but there is no matching entry in `maps`.

## Hot half: `scan.sh` and `hotjoin/`

```sh
cd /home/dev/projects/machsmith
. round3/env.sh && r3_require_unlocked
nice -n 10 bash -c '. round3/env.sh; cd round3/detector && msx_cargo r3-detector build --release -j 6 --offline'
round3/detector/scan.sh <tree> <package[,package...]> <bench-binary> <profile-dir>... --out <dir> [--name NAME]
```

`scan.sh` runs the static half over `<tree>` (writing `<dir>/static.json`), then joins its sites
with the flat profiles of `<bench-binary>` (writing `<dir>/hot-<NAME>.json`, `NAME` defaulting to
the binary's file name). A `<profile-dir>` is one workload directory as `profile.sh` writes it:
one `<case>.script` per case (`perf script --no-demangle -F ip,sym,symoff,dso`, flat, no call
graph), `<case>.mmap`, `cases.json`. Give every profile of the workload (A, B, C) in one call.
Nothing is recorded, built or filtered. Give relative paths; they are written into the output.
The same command twice gives byte-identical files (tested). If the binary was built from another
checkout of the tree, name that checkout's absolute path with `--source-prefix`.

Parts: `hotjoin/hotjoin.py` (the join, Python standard library), `machsmith-hotsym` (a second
binary of this package: inline frame chains and demangling through the `addr2line`/`gimli` crates,
because binutils `addr2line` loses frames on LTO binaries), `llvm-nm` and `llvm-objdump` from the
pinned toolchain, `hotjoin/report.py` (Markdown tables and an expected-first-finding check).

Tests: `python3 -B -m unittest discover -s round3/detector/hotjoin` (after `. round3/env.sh` and
the release build). The end-to-end tests compile `hotjoin/fixture/` with `rustc -O -g` and join it
with a synthetic profile (one sample per instruction); no profile is recorded.

### The attribution rule (frozen)

**Samples.** Every non-blank line of a case's `.script` is one sample. A line that is not a sample
is counted in `lines_unparsed`; if more than 1% of a profile's lines are, the run is refused.
Samples at a kernel address are dropped (`kernel_samples_dropped`). The case's sample count, the
denominator of every share, is all remaining samples, in every DSO. Each is in exactly one of:
`samples_other_dso`; `unsymbolised_bench_samples` (in the bench binary, symbol unknown to
`llvm-nm` or not unique); `samples_no_debug` (the address has no frame in the debug info);
`bench_samples_with_frames` (tested).

**Chain.** `machsmith-hotsym` gives, for the address, the inlined frames innermost first, ending
with the physical function; each frame has a function name, and the file and line of the code in
that function (for an outer frame, the line the inner one was called from). Debug info it cannot
read (none in the binary, split DWARF) is an error, not an empty chain.

**Group frames.** A frame is a group frame when the path of its function, with generic arguments
removed, starts with one of

    core::hash::    std::hash::    hashbrown::    std::collections::hash::

For a method written `<Type as Trait>::m` the test is applied to `Type` and to `Trait`; for
`<Type>::m`, to `Type`. So the hashers (`core::hash::sip`, `std::hash::random::DefaultHasher`,
`RandomState::hash_one`), every `Hash` impl (`<K as core::hash::Hash>::hash`), the hashbrown table
(`find`, `get`, `insert`, probing, control-byte matching) and std's `HashMap` / `HashSet` methods
are group frames. A map type or hasher that appears only as a generic argument does not make a
frame a group frame.

**Group samples and the caller (D3-19, corrected by D3-20).** A sample is a group sample when

- its **innermost** frame is a group frame; or
- its innermost frames are **Rust standard-library leaf code directly inside a group frame**:
  starting at the innermost frame, take the unbroken run of frames that are not group frames and
  whose source file is under `/rustc/<hash>/library/core/`, `library/alloc/` or `library/std/`;
  the frame right after that run must be a group frame. Nothing may lie between: no frame of the
  tree, of a dependency, or of anything else. This is `rotate_left` and `wrapping_add` inside a
  SipHash round, a pointer read inside the probe, the slice comparison of the key. A helper is
  recognised by where its source is, never by its name.

From that first group frame, walk outward over the unbroken run of group frames: the first frame
that is not a group frame is the **caller**, the code that performed the map operation, with the
line it did so on. The walk stops there, whatever lies further out.

- A closure body that runs inside a map call is not hashing: in
  `cache.entry(k).or_insert_with(|| heavy(k))` the instructions of `heavy` have a tree frame as
  their innermost frame, written on one line or on two. The same holds when the closure's body is
  library calls (`or_insert_with(|| k.rotate_left(7))`): the helper's innermost run ends at the
  closure, a tree frame, not at a group frame.
- A lookup made by a closure that itself runs under a map-typed frame belongs to the closure's
  line: `keys.iter().map(|k| ix.get(k)).collect::<HashMap<_, _>>()`,
  `m.values().filter(|v| set.contains(v)).count()`.
- What the rule does not count: a user `impl Hash` or `impl PartialEq` body, or a dependency's,
  inlined into the probe (its innermost frame is tree or dependency code), and library helpers
  that such a body calls.
- What it counts although it is not hashing: a library function passed straight to a map call
  with no closure of the tree in between (`or_insert_with(Vec::new)`, `or_default()` building a
  library type): its frames are library leaf code directly inside a group frame.

`std_leaf_samples` (per case) and `samples_std_leaf` (per finding) say how many of the group
samples, and of a finding's line-matched samples, came in through the library-leaf clause. They
are a breakdown: those samples are already in `group_samples` and in the finding's counts.

**Matching the caller to the static half.** With the caller's file under the scanned tree (the
tree's real path, or a `--source-prefix`), relative path `f`, and line `L`:

1. sites are grouped into **findings**, one per `file:line` (the line of the method name; several
   sites on one line are one finding, because a profile cannot tell them apart). A finding's lines
   are `expr_line..line`, the smallest `expr_line` of its sites;
2. **exact line first, for every kind of call:** the finding whose `line` is `L`
   (`samples_line_exact`); else an `unattributed` call whose `line` is `L`
   (`hash_samples_unattributed`); else an `unresolved` call whose `line` is `L`
   (`hash_samples_unresolved`);
3. **then expression ranges:** the finding whose lines contain `L`, the innermost one (greatest
   first line, then smallest last line): `samples_line_range`; else an `unattributed` call whose
   lines contain `L`; else an `unresolved` one;
4. else `hash_samples_no_site` (hashing in the tree at a line with no detector call: a map with
   another hasher, a map operation outside the rule's method set, or a miss of the static half;
   the 20 heaviest lines per case are listed);
5. caller's file not under the tree: `hash_samples_outside_tree` (the 20 heaviest caller functions
   per case are listed). The walk does not continue outward to look for tree code;
6. the caller has no file or no line in the debug info: the sample goes to a finding
   (`samples_function`) only when that finding is the one finding in the function of that name
   (compared without generic arguments, trait and closure segments) **and** its sites are the only
   access calls of any kind the static half saw in that function (`functions[].access_calls`,
   which includes calls resolved to other types); otherwise `hash_samples_no_line`.

The unit of a range match is the expression's lines. A map of another hasher accessed inside a
finding's receiver chain on those lines (`outer_fx.get(a).unwrap().get(&b)` spread over lines, the
default-hasher `.get(&b)` being the site) is credited to the finding: the static half lists no
call for the `outer_fx.get`, so nothing claims its line. `samples_line_exact` and
`samples_line_range` are reported apart so this can be seen.

**Out-of-line group functions.** When every frame of a group sample up to the physical function is
a group frame (a `Hasher::write`, a `HashMap::insert` or a `reserve_rehash` that was not inlined),
a flat profile does not say who called it. The rule: take every direct `call` or `jmp` (tail call)
instruction in the binary whose target is that function's first address; keep those that lie in a
physical function with at least one sample in the same case ("live"); give each a caller by the
rule above applied to the call instruction's own chain (a call made from code whose innermost
frame is not a group frame has that code's own line as the caller; a call made from inside another
out-of-line group function takes that function's callers, recursively). A live call site with no
frames or no line is a caller too (`no_line`), and the function-level match of step 6 is never
used for a call site. If all live call sites lead to one finding, the function's samples go to it
(`samples_out_of_line`); if they lead to one bucket, to that bucket; if they lead to more than one
finding or bucket, to `hash_samples_shared_callee` (each candidate finding also gets them in
`samples_shared_candidate`); if there is no live direct call site, to `hash_samples_no_caller`.

**libc `memcmp` / `bcmp`.** Samples inside the implementation the dynamic linker selects are
counted per case in `libc_compare_samples`. They are not group samples and are never attributed:
Rust calls them through a register, so there is no direct call site, and a flat profile has no
caller. (`null` when the libc of the profile cannot be identified on this host.)

Every group sample is in exactly one of `attributed_to_sites`, `hash_samples_unattributed`,
`hash_samples_unresolved`, `hash_samples_no_site`, `hash_samples_outside_tree`,
`hash_samples_no_line`, `hash_samples_shared_callee`, `hash_samples_no_caller`; they sum to
`group_samples` (tested). Nothing is filtered by hand, and no codebase is named in the code.

**Inputs that are refused** (exit status 1, no output file): `cases.json` missing, unreadable or
without an entry for a script; a `.mmap` missing, or recording for the bench binary a build id
other than `--binary`'s; a binary with no build id; a profile with bench samples none of which has
debug info; a profile in which no sample has a source path under the tree (wrong tree, or the
binary was built from another checkout: `--source-prefix`); more than 1% of script lines not
samples; a static JSON without `functions`; debug info `machsmith-hotsym` cannot read.

### Hot, and the ranking (frozen)

- A finding's attributed samples in a case of a profile are
  `samples_line_exact + samples_line_range + samples_function + samples_out_of_line`. Its
  **share** is `100 × attributed / samples of the case`. There is one share; it is a
  **lower bound** (see "Limits"). The shares in the output are rounded to 4 decimals; nothing is
  decided on them.
- A finding is **shown hot in a case** when, in every profile given,
  `100 × attributed >= 3 × samples of the case`, in integers. A case missing from a profile is
  not hot. A finding is **shown hot** when it is shown hot in at least one case. A finding that is
  not shown hot is not shown to be cold.
- Its **lowest share** in a case is the minimum over the profiles of `attributed / samples`
  (0 where the case is missing). Its **score** is the maximum over cases of its lowest share.
  Findings are ranked by score, highest first, compared as exact fractions; equal scores in order
  of the finding id (`file:line`, as a string). Rank 1 is the first. Only findings with at least
  one attributed or shared-candidate sample are listed.
- `hot_depends_on_inference` is true for a finding that is shown hot but would not be on
  `samples_line_exact + samples_line_range` alone, that is, whose status rests on the out-of-line
  rule or the function-level match.
- `share_with_shared_callee` (attributed plus `samples_shared_candidate`) is for information. It
  is not a bound: libc compare, `no_caller` and `no_line` samples are not in it, and a shared
  callee's samples are added to every candidate.

One `scan.sh` call is one workload; ranks are per workload.

### `hot-<NAME>.json`

Keys sorted, no timestamps. `tool_version`, `static_tool_version`, `name`, `threshold_percent`,
`inputs` (`static` and `binary` with path and sha256, `profiles`), `cases`, `counts`
(`static_sites`, `static_findings`, `findings_with_samples`, `hot_findings`, `samples`,
`bucket_totals`, `other_totals`), and

- `findings[]`, in rank order: `id`, `rank`, `score`, `hot`, `hot_cases`,
  `hot_depends_on_inference`, `file`, `line`, `expr_line`, `function`, `package`, `target`,
  `cfg_test`, `sites[]` (the static half's fields), and `per_case.<case>`: `min_share`, `hot`,
  `profiles[]` in the order given, each with `share`, `share_with_shared_callee`,
  `samples_line_exact`, `samples_line_range`, `samples_line` (their sum), `samples_function`,
  `samples_out_of_line`, `samples_shared_candidate`, `samples_std_leaf` (a breakdown, see above),
  `in_profile`;
- `profiles[]`: `dir`, `samples`, `kernel_samples_dropped`, `lines_unparsed`,
  `libc_compare_available`, and `cases.<case>`: `samples`, `samples_other_dso`,
  `unsymbolised_bench_samples`, `samples_no_debug`, `bench_samples_with_frames`,
  `bench_samples_with_tree_frames`, `std_leaf_samples`, `kernel_samples_dropped`,
  `lines_unparsed`, `buckets`, `libc_compare_samples`, `no_site_locations[]`,
  `outside_tree_callers[]`, `shared_callees[]` (function, samples, candidates; the 20 heaviest of
  each).

The output is byte-identical for the same inputs **on the same host**: `libc_compare_samples`
depends on which `memcmp` this host's libc and CPU select.

### Limits of the hot half

- **Every share is a lower bound.** Not in any finding's share: samples in an out-of-line
  function that several live callers share, libc's `memcmp`, user or dependency `Hash` /
  `PartialEq` bodies inlined into the probe. On CQLite's `partition_lookup` the known site's
  lowest share per case is 59.9 to 67.5%; round 2's hand-defined group (all of `lookup_partition`,
  `Hasher::write` and `bcmp`) was 96 to 97% of the workload. A site with a true share a little
  above 3% can therefore go unshown. Code built with less inlining (no LTO, `opt-level` below 3)
  is hit harder.
- **The library-leaf clause depends on where the standard library's source is recorded.** It
  recognises `/rustc/<hash>/library/{core,alloc,std}/`, the paths of the toolchain's prebuilt
  standard library. A binary built with `-Z build-std`, with remapped paths, or with a
  locally-built toolchain records other paths; its helpers then do not count and shares drop to
  the innermost-frame-only level (on `partition_lookup`, 37.9 to 47.6%).
- **The caller rule was changed twice before the freeze, both times around a run on CQLite.**
  "Outside the outermost group frame" (`86fbef7`) became "innermost frame is a group frame"
  (D3-19, `445fb85`), then library leaf helpers were added back (D3-20).
  `round3/results/detector/recall-check.md` reports all three runs. CQLite is the codebase the
  detector is tuned on; the rule has met no other.
- **The liveness test can misattribute.** An out-of-line function's samples go to the one live
  caller. A caller is not live when it has no sample of its own in the case, which happens to a
  caller that never got sampled and equally to one that runs rarely but whose callee is heavy
  (one call that rehashes a large table). If such a caller is the true one and exactly one other
  caller is live, the samples go to the wrong finding. `hot_depends_on_inference` marks the
  findings whose status rests on this rule.
- **Indirect calls are invisible.** A group function reached only through a function pointer or a
  vtable (`dyn Hasher`, `dyn Fn`) lands in `no_caller`.
- **A line, or an expression's lines, is the unit.** Two map operations on one line are one
  finding. A line with a detector site and a map of another hasher gets both maps' samples, and so
  does a finding's line range (see "Matching"). A caller line inside two expressions goes to the
  inner one.
- **Iteration, clone and drop are group frames too.** Any frame under `hashbrown::` or
  `std::collections::hash::` is a group frame: `iter`, `values`, `clone`, `drop`, `extend`,
  `reserve`. On a line that also has a detector site their samples are credited to it; elsewhere
  they are in `no_site`. Value moves in `insert` and in-place growth count the same way.
  Allocation and `memcpy` done by out-of-line callees are not counted.
- **Any `core::hash` frame is a group frame.** Hashing done for another purpose (a sharding hash,
  a bloom filter) on a line that also has a detector site is attributed to that site.
- **It needs line tables for the scanned crates** and inline information in the binary. Without
  a line a sample falls to the function-level match or to `no_line`.
- **The 3% is of the whole case**, harness samples included; in-process profiler work (pprof) is
  in the denominator.
- libc compare counting assumes the profile was taken on this host with this libc and CPU.
- Legacy symbol mangling is covered by name tests only; the pinned toolchain emits v0.
- The source tree must be the one the binary was built from: lines are compared as numbers. The
  build id ties the profile to the binary; nothing ties the binary to the tree but the paths.

