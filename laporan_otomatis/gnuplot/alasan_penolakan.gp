load "gnuplot/umum.gp"
set output "gambar/alasan_penolakan.pdf"
set xlabel "Alasan Penolakan"
set ylabel "Jumlah Surat Mati"
set style data histograms
set style fill pattern 2 border -1
set boxwidth 0.7
set xtics rotate by -25 right noenhanced font ",8"
set bmargin 6
set yrange [0:*]
unset key
plot "dat/alasan_penolakan.dat" using 3:xtic(2) lc rgb "#444444" fillstyle pattern 2
