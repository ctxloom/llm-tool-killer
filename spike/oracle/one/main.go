// one lowers a single command from stdin with the reference Go lowering.
package main

import (
	"context"
	"encoding/json"
	"fmt"
	"io"
	"os"

	"spike/oracle/ir"
	"spike/oracle/shell"
)

func main() {
	b, _ := io.ReadAll(os.Stdin)
	env := map[string]string{"HOME": "/home/u", "SUBCMD": "test", "LTK_TEST_PROGRAM": "git", "PATH": "/usr/bin"}
	s, err := shell.NewWithEnv(env).Parse(context.Background(), ir.ShellBash, string(b))
	if err != nil {
		fmt.Println("go: ERR", err)
		return
	}
	var progs [][]string
	for _, c := range s.Commands() {
		progs = append(progs, c.Argv)
	}
	j, _ := json.Marshal(progs)
	fmt.Println("go (walk argv):", string(j))
}
