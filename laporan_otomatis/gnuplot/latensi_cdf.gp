load "laporan_otomatis/gnuplot/umum.gp"
set output "hasil/gbr/latensi_cdf.pdf"
set xlabel "Kelatenan Ujung ke Ujung (ms)"
set ylabel "Proporsi Kumulatif"
set key bottom right box opaque
set yrange [0:1.05]
set xrange [0:*]
plot "hasil/dat/latensi_cdf.dat" using 1:2 with steps lw 2 lt 1 lc rgb "#1f77b4" title "CDF Empiris (non-sintetis)", \
     "" using 1:2 with points pt 7 ps 0.7 lc rgb "#1f77b4" notitle, \
     "hasil/dat/latensi_p95.dat" using 1:2 with lines dt 2 lw 1.8 lc rgb "#d62728" title "Persentil ke-95 (p95)"
