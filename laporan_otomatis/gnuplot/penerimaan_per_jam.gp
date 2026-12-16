load "laporan_otomatis/gnuplot/umum.gp"
set output "hasil/gbr/penerimaan_per_jam.pdf"
set xlabel "Jam (UTC)" offset 0,-2.0
set ylabel "Jumlah Pesan"
set xtics rotate by 30 right noenhanced font ",7.5"
set bmargin 6.5
set lmargin 9
set rmargin 3
set tmargin 3.2
set key outside top center horizontal box opaque
set xrange [-0.5:*]
set yrange [0:*]
set offsets 0.2, 0.2, graph 0.12, 0
plot "hasil/dat/penerimaan_per_jam.dat" using 0:2:xtic(1) with linespoints lw 2 lt 1 dt 1 pt 7 ps 0.9 lc rgb "#1f77b4" title "Diterima", \
     "" using 0:3 with linespoints lw 2 lt 2 dt 2 pt 5 ps 0.9 lc rgb "#d62728" title "Ditolak", \
     "" using 0:4 with linespoints lw 2 lt 3 dt 4 pt 9 ps 0.9 lc rgb "#ff7f0e" title "Duplikat"
