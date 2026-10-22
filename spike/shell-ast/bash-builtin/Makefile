# make BASH_SRC=/path/to/bash-5.2.37   (an unpacked, unconfigured source tree: only
# command.h and include/stdc.h are read from it)
BASH_SRC ?= $(error set BASH_SRC to an unpacked bash-5.2.37 source tree)
ltk_ast.so: ltk_ast.c
	$(CC) -O2 -g -Wall -Wextra -shared -fPIC -I$(BASH_SRC) -I$(BASH_SRC)/include -o $@ $<
