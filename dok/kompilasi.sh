#!/usr/bin/env bash
set -euo pipefail

DOK_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "$DOK_DIR/.." && pwd)"

PDFLATEX_BIN="$(command -v pdflatex || true)"
if [ -z "$PDFLATEX_BIN" ] && [ -x "/c/Users/User/AppData/Local/Programs/MiKTeX/miktex/bin/x64/pdflatex.exe" ]; then
  PDFLATEX_BIN="/c/Users/User/AppData/Local/Programs/MiKTeX/miktex/bin/x64/pdflatex.exe"
fi

BIBTEX_BIN="$(command -v bibtex || true)"
if [ -z "$BIBTEX_BIN" ] && [ -x "/c/Users/User/AppData/Local/Programs/MiKTeX/miktex/bin/x64/bibtex.exe" ]; then
  BIBTEX_BIN="/c/Users/User/AppData/Local/Programs/MiKTeX/miktex/bin/x64/bibtex.exe"
fi

if [ -z "$PDFLATEX_BIN" ] || [ -z "$BIBTEX_BIN" ]; then
  echo "Galat: pdflatex atau bibtex tidak ditemukan" >&2
  exit 1
fi

KERJA_BASE="${TMPDIR:-${TEMP:-/tmp}}"
KERJA_DIR="$(mktemp -d "$KERJA_BASE/dok5c.XXXXXX")"
trap 'rm -rf "$KERJA_DIR"' EXIT

mkdir -p "$KERJA_DIR/gbr"
cp "$DOK_DIR/laporan.tex" "$KERJA_DIR/laporan.tex"
cp "$DOK_DIR/referensi.bib" "$KERJA_DIR/referensi.bib"

if [ -f "$ROOT_DIR/hasil/perantara/nilai.tex" ]; then
  cp "$ROOT_DIR/hasil/perantara/nilai.tex" "$KERJA_DIR/nilai.tex"
elif [ -f "$ROOT_DIR/laporan_otomatis/templat/nilai_contoh.tex" ]; then
  cp "$ROOT_DIR/laporan_otomatis/templat/nilai_contoh.tex" "$KERJA_DIR/nilai_contoh.tex"
fi

if [ -f "$ROOT_DIR/laporan_otomatis/templat/nilai_contoh.tex" ]; then
  cp "$ROOT_DIR/laporan_otomatis/templat/nilai_contoh.tex" "$KERJA_DIR/nilai_contoh.tex"
fi

shopt -s nullglob
for gbr in "$ROOT_DIR/hasil/gbr/"*.pdf; do
  cp "$gbr" "$KERJA_DIR/gbr/"
done
shopt -u nullglob

echo "[1/3] Kompilasi dok/laporan.tex di direktori kerja terisolasi (tanpa -shell-escape)"
(
  cd "$KERJA_DIR"
  timeout 120 "$PDFLATEX_BIN" -interaction=nonstopmode -no-shell-escape laporan.tex > pdflatex1.log 2>&1 || true
  timeout 60 "$BIBTEX_BIN" laporan > bibtex.log 2>&1 || true
  timeout 120 "$PDFLATEX_BIN" -interaction=nonstopmode -no-shell-escape laporan.tex > pdflatex2.log 2>&1 || true
  timeout 120 "$PDFLATEX_BIN" -interaction=nonstopmode -no-shell-escape laporan.tex > pdflatex3.log 2>&1 || true
)

cp "$KERJA_DIR/laporan.log" "$DOK_DIR/laporan.log"

if [ ! -f "$KERJA_DIR/laporan.pdf" ]; then
  echo "Galat: laporan.pdf gagal diterbitkan. Periksa $DOK_DIR/laporan.log" >&2
  exit 1
fi

ERR_CNT="$(grep -c '^!' "$DOK_DIR/laporan.log" || true)"
CITE_CNT="$(grep -c 'Citation .* undefined' "$DOK_DIR/laporan.log" || true)"
REF_CNT="$(grep -c 'Reference .* undefined' "$DOK_DIR/laporan.log" || true)"

echo "[2/3] Pemeriksaan log: error=!=$ERR_CNT, sitasi_tak_terdefinisi=$CITE_CNT, rujukan_tak_terdefinisi=$REF_CNT"
if [ "$ERR_CNT" -ne 0 ] || [ "$CITE_CNT" -ne 0 ] || [ "$REF_CNT" -ne 0 ]; then
  echo "Galat: kompilasi belum bersih; periksa $DOK_DIR/laporan.log" >&2
  exit 1
fi

cp "$KERJA_DIR/laporan.pdf" "$DOK_DIR/laporan.pdf"
sha256sum "$DOK_DIR/laporan.pdf" > "$DOK_DIR/laporan.pdf.sha256"

echo "[3/3] Selesai: $DOK_DIR/laporan.pdf"
cat "$DOK_DIR/laporan.pdf.sha256"
