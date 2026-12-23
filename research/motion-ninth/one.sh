#!/bin/bash
# one.sh MODE FILE: MODE is off, C, D or note. Writes $S/js/NAME.MODE.{json,txt,code}
m=$1; f=$2; n=$(basename "$f"); o=$S/js/$n.$m
case $m in off) ;; C) export SEIZURECHECK_MOTION_REVIEW=2 SEIZURECHECK_MOTION_FORM=C;; D) export SEIZURECHECK_MOTION_REVIEW=2;; note) export SEIZURECHECK_MOTION_REVIEW=3;; esac
s=$(date +%s); "$SC" --no-html --threads ${T:-3} --memory-mb ${M:-1300} --json "$o.json" "$f" > "$o.txt" 2>&1; echo $? > "$o.code"
echo "$m $n exit $(cat "$o.code") $(( $(date +%s) - s )) s"
