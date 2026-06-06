# Tests "queue" data type
load("assert.star", "assert")

assert.eq("testdata/load.star testdata/shell.star", rblf_shell("ls -1 testdata/shell.star testdata/load.star 2>&1"))
assert.eq("testdata/shell.star", rblf_shell("echo testdata/shell.sta*"))
