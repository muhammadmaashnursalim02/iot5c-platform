load "laporan_otomatis/gnuplot/umum.gp"
set output "hasil/gbr/ota_timeline.pdf"
set xlabel "Waktu sejak kampanye dimulai (detik)"
set ylabel "Kampanye / Perangkat" offset 0.5,0
set lmargin at screen 0.30
set rmargin at screen 0.96
set ytics 1 noenhanced font ",7.5"
set yrange [-0.6:*]
set xrange [0:*]
unset key
unset grid
set style fill solid 0.85 border lc rgb "#555555"
set linetype 1 lc rgb "#64748b"
set linetype 2 lc rgb "#2563eb"
set linetype 3 lc rgb "#0891b2"
set linetype 4 lc rgb "#d97706"
set linetype 5 lc rgb "#ea580c"
set linetype 6 lc rgb "#7c3aed"
set linetype 7 lc rgb "#16a34a"
set linetype 8 lc rgb "#dc2626"
set linetype 9 lc rgb "#991b1b"
set linetype 10 lc rgb "#94a3b8"
plot "hasil/dat/ota_timeline.dat" using (($2+$3)/2):1:(($3-$2)/2):(0.32):4:ytic(5) with boxxyerror lc variable notitle
