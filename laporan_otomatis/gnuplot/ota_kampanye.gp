load "gnuplot/umum.gp"
set output "gambar/ota_kampanye.pdf"
set xlabel "ID Kampanye OTA"
set ylabel "Jumlah Potongan Firmware"
set style data histograms
set style histogram cluster gap 1
set style fill pattern 1 border -1
set boxwidth 0.75
set xtics noenhanced
set yrange [0:*]
plot "dat/ota_kampanye.dat" using 3:xtic(1) title "Target Potongan" lc rgb "#7f7f7f" fillstyle pattern 4, \
     "" using 6 title "Potongan Diterima" lc rgb "#2ca02c" fillstyle pattern 1
