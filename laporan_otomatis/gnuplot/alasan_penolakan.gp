load "laporan_otomatis/gnuplot/umum.gp"
set output "hasil/gbr/alasan_penolakan.pdf"
set xlabel "Alasan Penolakan" offset 0,-3.2
set ylabel "Jumlah Surat Mati"
set style data histograms
set style fill pattern 2 border -1
set boxwidth 0.7
set xtics rotate by 35 right noenhanced font ",7.5"
set bmargin 7.8
set lmargin 9
set rmargin 3
set yrange [0:*]
set offsets 0, 0, graph 0.1, 0
unset key
clean(s) = (i = strstrt(s, '_'), i > 0 ? s[1:i-1].' '.clean(s[i+1:*]) : s)
plot "hasil/dat/alasan_penolakan.dat" using 3:xtic(clean(stringcolumn(2))) lc rgb "#444444" fillstyle pattern 2
