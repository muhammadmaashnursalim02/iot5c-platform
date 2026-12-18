load "laporan_otomatis/gnuplot/umum.gp"
set output "hasil/gbr/inferensi_sebaran.pdf"
set xlabel "Label Inferensi" offset 0,-1.5
set ylabel "Jumlah Sampel Non-Sintetis"
set style data histograms
set style fill pattern 2 border -1
set boxwidth 0.6
set xtics rotate by 25 right noenhanced font ",8"
set bmargin 5.5
set lmargin 9
set rmargin 3
set yrange [0:*]
set offsets 0, 0, graph 0.12, 0
unset key
clean(s) = (i = strstrt(s, '_'), i > 0 ? s[1:i-1].' '.clean(s[i+1:*]) : s)
plot "hasil/dat/inferensi_label.dat" using 3:xtic(clean(stringcolumn(2))) lc rgb "#1f77b4" fillstyle pattern 2
