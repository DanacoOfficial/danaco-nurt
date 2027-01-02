# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           bench/complex/nurt_bench_complex/constants.py
# Responsibility:   Limits of the runs of the complex tasks.
# Dependencies:     none
# Author:           Danaco Official
# Version:          0.1.18, 2027-01-01
# License:          see the LICENSE file or https://www.danaco-group.pl

"""Limits of the runs of the complex tasks.

The limits are the same for every run, so that the results of two runs can be
compared; they are constants and not settings. Times are in seconds.
"""

# Call of a reference solution and preparation or teardown of a task.
CALL_TIMEOUT = 300
SETUP_TIMEOUT = 300
# Program of a check of the oracle that names no limit of its own.
CHECK_TIMEOUT = 90
# Call of an engine in the comparison, and the start of its process.
CALL_TIMEOUT_SECONDS = 120
START_TIMEOUT_SECONDS = 30
# Largest file, in bytes, whose content before a run is compared with what the run kept.
PRESERVED_FILE_LIMIT = 64 * 1024 * 1024

# Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
