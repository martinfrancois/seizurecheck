#!/usr/bin/env bash
set -euo pipefail
uname -a; nproc; free -m
mkdir /gate; cp -r gate programs clips /gate/; cd /gate; chmod +x programs/*
bash gate/gate.sh programs/seizurecheck-plain programs/seizurecheck-mimalloc clips out 400 3
