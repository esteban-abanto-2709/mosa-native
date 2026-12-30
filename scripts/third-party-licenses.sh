#!/usr/bin/env bash
set -euo pipefail

output=$1
target=x86_64-pc-windows-msvc

cargo about generate --locked --fail -m crates/app/Cargo.toml -c about.toml about.hbs -o "$output"

cargo metadata --locked --format-version 1 --filter-platform "$target" |
  grep -oE '"manifest_path":"[^"]+[/\\]registry[/\\][^"]+"' |
  cut -d '"' -f 4 | tr -s '\\' '/' | sort |
  while read -r manifest; do
    crate=$(dirname "$manifest")
    find "$crate" -type f \( -iname 'license-*' -o -iname 'notice*' \) \
      -not -iname 'license-apache*' -not -iname 'license-mit*' -not -iname 'license-bsd*' \
      -not -iname 'license-zlib*' -not -iname 'license-0bsd*' -not -iname 'license-cc0*' \
      -not -iname 'license-boost*' -not -iname 'license-unlicense*' \
      -not -path '*/tests/*' -not -path '*/examples/*' | sort |
      while read -r notice; do
        printf '\n%080d\n' 0 | tr 0 =
        printf 'Notice in %s: %s\n\n' "$(basename "$crate")" "${notice#"$crate"/}"
        cat "$notice"
      done
  done >> "$output"

{
  printf '\n%080d\n' 0 | tr 0 =
  printf 'Phosphor Icons: https://github.com/phosphor-icons/core\n\n'
  cat crates/app/assets/phosphor-LICENSE.txt
  printf '\n%080d\n' 0 | tr 0 =
  printf 'Source Serif 4: https://github.com/adobe-fonts/source-serif\n\n'
  cat crates/app/assets/source-serif-LICENSE.txt
  printf '\n%080d\n' 0 | tr 0 =
  printf 'Chromium hand cursors: https://github.com/chromium/chromium\n\n'
  cat crates/app/assets/chromium-LICENSE.txt
} >> "$output"

grep -q 'Lucide Icons and Contributors' "$output"
