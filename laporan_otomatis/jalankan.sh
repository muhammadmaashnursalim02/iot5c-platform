#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -lt 2 ]; then
  echo "Pemakaian: $0 <YYYY-MM-DD_awal> <YYYY-MM-DD_akhir>" >&2
  exit 1
fi

AWAL="$1"
AKHIR="$2"

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
HASIL_DIR="$ROOT_DIR/hasil"

if [ -f "$ROOT_DIR/.env" ]; then
  set -a
  # shellcheck disable=SC1091
  source "$ROOT_DIR/.env"
  set +a
fi

GNUPLOT_BIN="$(command -v gnuplot || true)"
if [ -z "$GNUPLOT_BIN" ] && [ -x "/c/Program Files/gnuplot/bin/gnuplot.exe" ]; then
  GNUPLOT_BIN="/c/Program Files/gnuplot/bin/gnuplot.exe"
fi

PDFLATEX_BIN="$(command -v pdflatex || true)"
if [ -z "$PDFLATEX_BIN" ] && [ -x "/c/Users/User/AppData/Local/Programs/MiKTeX/miktex/bin/x64/pdflatex.exe" ]; then
  PDFLATEX_BIN="/c/Users/User/AppData/Local/Programs/MiKTeX/miktex/bin/x64/pdflatex.exe"
fi

BIBTEX_BIN="$(command -v bibtex || true)"
if [ -z "$BIBTEX_BIN" ] && [ -x "/c/Users/User/AppData/Local/Programs/MiKTeX/miktex/bin/x64/bibtex.exe" ]; then
  BIBTEX_BIN="/c/Users/User/AppData/Local/Programs/MiKTeX/miktex/bin/x64/bibtex.exe"
fi

if [ -z "$GNUPLOT_BIN" ] || [ -z "$PDFLATEX_BIN" ]; then
  echo "gnuplot atau pdflatex tidak ditemukan" >&2
  exit 1
fi

winpath() {
  if command -v cygpath >/dev/null 2>&1; then
    cygpath -m "$1"
  else
    printf '%s\n' "$1"
  fi
}

KERJA_BASE="${TMPDIR:-${TEMP:-/tmp}}"
KERJA_DIR="$(mktemp -d "$KERJA_BASE/laporan5c.XXXXXX")"
trap 'rm -rf "$KERJA_DIR"' EXIT

mkdir -p "$SCRIPT_DIR/dat" "$SCRIPT_DIR/gambar" "$HASIL_DIR"
mkdir -p "$KERJA_DIR/gambar"

echo "[1/5] Agregasi SQL -> dat/"
python "$(winpath "$SCRIPT_DIR/tools/agregasi.py")" --awal "$AWAL" --akhir "$AKHIR" --keluar "$(winpath "$SCRIPT_DIR/dat")"

echo "[2/5] Hitung statistik -> hasil/stat.json"
python "$(winpath "$SCRIPT_DIR/tools/statistik.py")" --masukan "$(winpath "$SCRIPT_DIR/dat")" --keluar "$(winpath "$HASIL_DIR/stat.json")"
sha256sum "$HASIL_DIR/stat.json" > "$HASIL_DIR/stat.json.sha256"

echo "[3/5] Render grafik gnuplot -> gambar/*.pdf"
(
  cd "$SCRIPT_DIR"
  for gp in gnuplot/penerimaan_per_perangkat.gp gnuplot/alasan_penolakan.gp gnuplot/latensi_cdf.gp gnuplot/ota_kampanye.gp; do
    "$GNUPLOT_BIN" "$gp"
  done
)

echo "[4/5] Bangkitkan nilai.tex & tabel rincian"
python "$(winpath "$SCRIPT_DIR/tools/bangkit_nilai.py")" --stat "$(winpath "$HASIL_DIR/stat.json")" --keluar "$(winpath "$KERJA_DIR/nilai.tex")"

cp "$SCRIPT_DIR/templat/laporan.tex" "$KERJA_DIR/laporan.tex"
cp "$SCRIPT_DIR/templat/nilai_contoh.tex" "$KERJA_DIR/nilai_contoh.tex"
cp "$SCRIPT_DIR/templat/referensi.bib" "$KERJA_DIR/referensi.bib"
cp "$SCRIPT_DIR/gambar/"*.pdf "$KERJA_DIR/gambar/"

echo "[5/5] Kompilasi pdflatex (tanpa -shell-escape)"
(
  cd "$KERJA_DIR"
  timeout 120 "$PDFLATEX_BIN" -interaction=nonstopmode -no-shell-escape laporan.tex > pdflatex1.log 2>&1 || true
  if [ -n "$BIBTEX_BIN" ]; then
    timeout 60 "$BIBTEX_BIN" laporan > bibtex.log 2>&1 || true
  fi
  timeout 120 "$PDFLATEX_BIN" -interaction=nonstopmode -no-shell-escape laporan.tex > pdflatex2.log 2>&1 || true
  if ! timeout 120 "$PDFLATEX_BIN" -interaction=nonstopmode -no-shell-escape laporan.tex > pdflatex3.log 2>&1; then
    tail -n 30 pdflatex3.log >&2
    exit 1
  fi
)

if grep -qE '^!|Citation .* undefined|Reference .* undefined' "$KERJA_DIR/laporan.log"; then
  echo "Kesalahan atau rujukan belum terdefinisi pada laporan.log:" >&2
  grep -nE '^!|Citation .* undefined|Reference .* undefined' "$KERJA_DIR/laporan.log" >&2
  exit 1
fi

TANGGAL_OUT="${AKHIR//-/}"
OUT_PDF="$HASIL_DIR/laporan_${TANGGAL_OUT}.pdf"
cp "$KERJA_DIR/laporan.pdf" "$OUT_PDF"
cp "$KERJA_DIR/laporan.log" "$HASIL_DIR/laporan_${TANGGAL_OUT}.log"
sha256sum "$OUT_PDF" > "$HASIL_DIR/laporan.sha256"

echo "SELESAI: $OUT_PDF"
cat "$HASIL_DIR/stat.json.sha256"
cat "$HASIL_DIR/laporan.sha256"
