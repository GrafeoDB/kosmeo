#!/usr/bin/env bash
# Which CI jobs a change needs: reads changed paths, one per line, on stdin, or takes --all, and
# prints one `flag=true|false` line per flag for $GITHUB_OUTPUT. The first rule a path matches decides its flags; a
# path no rule names sets every flag, so a new folder can't skip CI. `rust` is set by any Rust source or manifest,
# for the fmt and clippy job.
set -u
engine=false python=false wasm=false view=false docs=false lab=false rust=false

every() { engine=true python=true wasm=true view=true docs=true lab=true rust=true; }

if [ "${1:-}" = "--all" ]; then
  every
else
  while IFS= read -r path; do
    [ -z "$path" ] && continue
    # The benchmarks are run by hand: a workspace of their own that no job builds
    case "$path" in bench/*) continue ;; esac
    case "$path" in
      *.rs | Cargo.toml | */Cargo.toml | Cargo.lock) rust=true ;;
    esac
    case "$path" in
      view/*) view=true ;;
      crates/bindings/python/*) python=true ;;
      crates/bindings/wasm/*) wasm=true view=true ;;
      crates/* | recipes/* | rust-toolchain.toml | Cargo.toml | Cargo.lock | clippy.toml | deny.toml)
        engine=true python=true wasm=true view=true ;;
      scripts/build-wasm.* | scripts/check-*.ts | scripts/adapter-types/* | scripts/bundlers/* | scripts/build_js.py | scripts/inline_wasm.py | scripts/self_types.py | scripts/test_self_types.py | scripts/check_jsr.py | scripts/test_check_jsr.py)
        wasm=true view=true ;;
      scripts/check-view-boundary.sh | scripts/test_check_view_boundary.sh) view=true ;;
      scripts/publish_order.py | scripts/test_publish_order.py) engine=true ;;
      scripts/check_sdist.py | scripts/test_check_sdist.py) python=true ;;
      lab/*) lab=true ;;
      docs/* | site/* | overrides/* | mkdocs.yml) docs=true ;;
      */*) every ;;
      *.md) docs=true ;;
      *) every ;;
    esac
  done
fi

for flag in engine python wasm view docs lab rust; do
  echo "$flag=${!flag}"
done
