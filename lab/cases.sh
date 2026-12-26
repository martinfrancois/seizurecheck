for enc in none x264-8 x264-18 x264-23 x265-23 mpeg2-4; do
 for c in "3 10 10 60 20" "3 7 7 60 20" "4 7 7 60 20" "3 10 9 60 20" "-3 7 7 60 20" "2 10 10 60 20" "5 13 13 60 20" "7 30 26 60 50"; do echo "$enc fail pulse $c"; done
 echo "$enc fail dark 3 10 20"
 for c in "alias 23 10 20 60 10" "alias 17 10 20 60 10" "alias 43 10 20 60 10" "alias 23 7 20 60 10" "alias 23 10 20 25 10" "random 23 10 20 60" "random 24 8 20 25" "pulse 3 10 10 0 20" "pulse 3 7 7 0 20" "pulse 5 10 9 0 20" "half 3" "step 3"; do echo "$enc pass $c"; done
done
for c in "soft 3.5 10 20 1 255 20" "soft 3.5 7.5 20 1 255 20" "soft 4.3 8.5 20 2 255 20" "soft 3.1 10 20 3 255 20" "soft 5.37 12 26 2 255 0" "soft 2.6 9.5 20 2 255 0" "soft 3.5 7.5 15 2 255 0" "sine 3.5 20 255 20" "sine 4.3 16 255 0" "sine 3.3 30 255 0" "sine 2.5 18 255 0" "opposite 3"; do echo "none pass $c"; echo "x264-18 pass $c"; done
for enc in none x264-8@15 x264-18; do for c in "alias 23 10 20 25 10" "alias 23 7 20 30 10" "alias 17 10 20 20 8" "alias 43 10 20 25 10" "alias 43 10 20 25 20" "alias 23 10 20 30 6" "pulse 3 10 10 25 20"; do case $c in pulse*) w=fail;; *) w=pass;; esac; echo "$enc $w $c"; done; done
for f in 25 30; do for enc in none x264-18; do for c in "alias 23 10 20 30 10" "alias 23 10 20 40 12" "alias 24 8 20 50 14" "alias 17 10 20 25 12" "alias 43 10 20 30 24"; do echo "$enc@$f pass $c"; done; for c in "3 7 7 60 20" "3 10 9 60 20" "5 13 13 60 20"; do echo "$enc@$f fail pulse $c"; done; done; done
