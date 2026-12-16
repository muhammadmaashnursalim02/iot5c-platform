load "laporan_otomatis/gnuplot/umum.gp"
set output "hasil/gbr/ota_kampanye.pdf"
set xlabel "ID Kampanye OTA"
set ylabel "Jumlah Potongan Firmware"
set style data histograms
set style histogram cluster gap 1
set style fill pattern 1 border -1
set boxwidth 0.75
set xtics noenhanced font ",8"
set yrange [0:*]
set key outside top center horizontal box opaque
set tmargin 3.2
set offsets 0, 0, graph 0.12, 0
plot "hasil/dat/ota_kampanye.dat" using 3:xtic(1) title "Target Potongan" lc rgb "#7f7f7f" fillstyle pattern 4, \
     "" using 6 title "Potongan Diterima" lc rgb "#2ca02c" fillstyle pattern 1
