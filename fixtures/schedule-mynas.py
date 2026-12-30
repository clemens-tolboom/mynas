#!/usr/bin/env python3
"""Offline stand-in for the scheduler's mynas subprocess."""

import sys

sources = ["device/test-device", "cloud/test-cloud"]
args = sys.argv[1:]
if args == ["list"]:
    print("Backups")
    for source in sources:
        print(" ", source)
elif args == ["backup", "--source", sources[0], "--source", sources[1], "--dry-run"]:
    for source in sources:
        print("Preview only:", source)
else:
    sys.exit("The scheduler fixture only supports list and dry-run previews.")
