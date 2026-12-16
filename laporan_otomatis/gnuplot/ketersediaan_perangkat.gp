load "laporan_otomatis/gnuplot/umum.gp"
set output "hasil/gbr/ketersediaan_perangkat.pdf"
set xlabel "Perangkat"
set ylabel "Proporsi Waktu Daring (%)"
set style data histograms
set style fill pattern 1 border -1
set boxwidth 0.55
set xtics noenhanced
set yrange [0:115]
unset key
plot "hasil/dat/ketersediaan_ringkas.dat" using 2:xtic(1) lc rgb "#2ca02c" fillstyle pattern 1
