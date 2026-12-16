load "laporan_otomatis/gnuplot/umum.gp"
set output "hasil/gbr/penerimaan_per_perangkat.pdf"
set xlabel "Perangkat"
set ylabel "Jumlah Pesan"
set style data histograms
set style histogram cluster gap 1
set style fill pattern 1 border -1
set boxwidth 0.85
set xtics noenhanced
set yrange [0:*]
set key outside top center horizontal box opaque
set tmargin 3.2
set offsets 0, 0, graph 0.12, 0
plot "hasil/dat/penerimaan_perangkat.dat" using 2:xtic(1) title "Diterima" lc rgb "#1f77b4" fillstyle pattern 1, \
     "" using 3 title "Ditolak" lc rgb "#d62728" fillstyle pattern 4, \
     "" using 4 title "Duplikat" lc rgb "#ff7f0e" fillstyle pattern 2
