/* ltk_ast: a bash loadable builtin that parses shell text with bash's own
 * parser and prints the COMMAND tree as JSON. It never executes or expands:
 * it calls parse_string_to_command (the function command_substitute uses to
 * parse a $(...) body), walks the tree, and disposes of it.
 *
 *   enable -f ./ltk_ast.so ltk_ast
 *   ltk_ast              read the whole of stdin as one script, print one JSON line
 *   ltk_ast -c STRING    parse STRING (a word the caller already holds as data)
 *   ltk_ast -s           serve: read frames "<decimal length>\n<bytes>" from
 *                        stdin until EOF, one JSON line per frame
 *
 * Built against the bash-5.2.37 headers only (command.h, which needs no
 * config.h); everything else it uses from bash is declared below with the
 * signature it has in 5.2. ltk_ast_builtin_load refuses any other bash.
 *
 * Output: {"ok":true,"ast":[cmd...]} or {"ok":false,"error":"..."}.
 * A cmd is {"t":type, "flags":n, "redirs":[...], ...}; words are
 * {"w":text,"f":flags,"subs":[{"k":"$(" | "`" | "<(" | ">(", "src":text,
 * "ok":bool, "ast":[...] | "error":...}]}. Connection chains (; & && || |)
 * are flattened in order into {"t":"list","items":[cmd...],"ops":[op...]}:
 * bash's tree for them only encodes precedence, so that is lossless.
 */
#define _GNU_SOURCE
#include <errno.h>
#include <setjmp.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/types.h>
#include <unistd.h>

/* /bin/bash is built with all four (config.h defaults); they only add
 * union members, so the layout does not depend on them. */
#define SELECT_COMMAND 1
#define DPAREN_ARITHMETIC 1
#define COND_COMMAND 1
#define ARITH_FOR_COMMAND 1
#include "command.h"

/* ---- bash 5.2 internals (declared here; no config.h needed) ---- */
typedef int sh_builtin_func_t(WORD_LIST *);
struct builtin {
  char *name;
  sh_builtin_func_t *function;
  int flags;
  char *const *long_doc;
  const char *short_doc;
  char *handle;
};
#define BUILTIN_ENABLED 0x01
#define EXECUTION_SUCCESS 0
#define EXECUTION_FAILURE 1
#define EX_USAGE 258
#define SX_NOLONGJMP 0x0040
#define SX_NOERROR 0x1000

extern char *xparse_dolparen(char *, char *, int *, int);
extern void dispose_command(COMMAND *);
extern void reset_parser(void);
extern void xfree(void *);
extern sigjmp_buf top_level;
extern const char *dist_version;
extern const int patch_level;
extern int EOF_Reached;
extern int expand_aliases;
extern int last_command_exit_value;

/* Connector tokens: ';' '&' '|' are themselves; AND_AND / OR_OR are bison
 * token numbers, which ltk_ast_builtin_load calibrates instead of trusting. */
static int tok_and_and = -1, tok_or_or = -1;
static int max_depth = 1000;

/* ---- output buffer ---- */
typedef struct {
  char *b;
  size_t n, cap;
} buf;
static void put(buf *o, const char *s, size_t n) {
  if (o->n + n + 1 > o->cap) {
    size_t c = o->cap ? o->cap : 4096;
    while (o->n + n + 1 > c) c *= 2;
    char *nb = realloc(o->b, c);
    if (!nb) abort();
    o->b = nb;
    o->cap = c;
  }
  memcpy(o->b + o->n, s, n);
  o->n += n;
  o->b[o->n] = 0;
}
static void puts_(buf *o, const char *s) { put(o, s, strlen(s)); }
static void putf(buf *o, const char *fmt, long v) {
  char t[64];
  int k = snprintf(t, sizeof t, fmt, v);
  put(o, t, (size_t)k);
}
static void jstr(buf *o, const char *s) {
  put(o, "\"", 1);
  if (s)
    for (const unsigned char *p = (const unsigned char *)s; *p; p++) {
      unsigned char c = *p;
      if (c == '"' || c == '\\') {
        char e[2] = {'\\', (char)c};
        put(o, e, 2);
      } else if (c < 0x20 || c == 0x7f) {
        char e[8];
        snprintf(e, sizeof e, "\\u%04x", c);
        put(o, e, 6);
      } else if (c >= 0x80) {
        /* Pass valid UTF-8 through; escape stray bytes as U+DC00+byte
         * (lone surrogates, so the reader can tell they were not text). */
        int len = (c & 0xe0) == 0xc0 ? 2 : (c & 0xf0) == 0xe0 ? 3 : (c & 0xf8) == 0xf0 ? 4 : 0;
        int good = len > 0;
        for (int k = 1; good && k < len; k++)
          if ((p[k] & 0xc0) != 0x80) good = 0;
        if (good) {
          put(o, (const char *)p, (size_t)len);
          p += len - 1;
        } else {
          char e[8];
          snprintf(e, sizeof e, "\\u%04x", 0xdc00 + c);
          put(o, e, 6);
        }
      } else
        put(o, (const char *)p, 1);
    }
  put(o, "\"", 1);
}

/* ---- parsing ---- */
/* parse_string_to_command keeps only the LAST top-level command of a
 * multi-line string (parse_string overwrites *cmdp on every line), so this
 * is parse_string's loop with every command kept. It uses only exported
 * functions; the one struct it touches is BASH_INPUT's first three fields.
 *
 * bash reports a parse error inside $(...) of a non-interactive shell with
 * jump_to_top_level(FORCE_EOF), which would end the whole shell. Every parse
 * runs under our own top_level so that comes back here as an error. */
typedef struct {
  int type; /* enum stream_type */
  char *name;
  union {
    void *file;
    char *string;
    int buffered_fd;
  } location;
} bash_input_head;
extern bash_input_head bash_input;
extern COMMAND *global_command;
extern int current_token;
extern int line_number;
extern int parse_command(void);
extern void push_stream(int);
extern void pop_stream(void);
extern void with_input_from_string(char *, const char *);
extern void *save_parser_state(void *);
extern void restore_parser_state(void *);
extern void *save_input_line_state(void *);
extern void restore_input_line_state(void *);
extern void reset_readahead_token(void);

typedef struct {
  COMMAND **v;
  size_t n, cap;
} cmdvec;
static void cv_push(cmdvec *cv, COMMAND *c) {
  if (cv->n == cv->cap) {
    cv->cap = cv->cap ? cv->cap * 2 : 8;
    cv->v = realloc(cv->v, cv->cap * sizeof *cv->v);
    if (!cv->v) abort();
  }
  cv->v[cv->n++] = c;
}
static void cv_free(cmdvec *cv) {
  for (size_t i = 0; i < cv->n; i++) dispose_command(cv->v[i]);
  free(cv->v);
  cv->v = NULL;
  cv->n = cv->cap = 0;
}

/* Returns 0 and fills *out on success; -1 on a syntax error. */
static int safe_parse(char *src, cmdvec *out, int *jumped) {
  sigjmp_buf saved;
  volatile int rc = 0;
  volatile size_t iters = 0;
  size_t limit = strlen(src) + 2;
  int oexp = expand_aliases, oline = line_number;
  COMMAND *oglobal = global_command;
  void *ps = save_parser_state(NULL);
  void *ls = save_input_line_state(NULL);
  memcpy(&saved, &top_level, sizeof saved);
  *jumped = 0;
  expand_aliases = 0;
  push_stream(1);
  with_input_from_string(src, "ltk_ast");
  /* reset_parser() leaves token_to_read = '\n' (a fake newline for the next
   * yyparse), which restore_parser_state does not undo: clear it, or this
   * parse returns an empty command without reading anything. */
  reset_readahead_token();
  if (sigsetjmp(top_level, 0) == 0) {
    while (*bash_input.location.string || iters == 0) {
      if (++iters > limit) { /* no progress: refuse rather than spin */
        rc = -1;
        break;
      }
      global_command = NULL;
      if (parse_command() != 0) {
        if (global_command) dispose_command(global_command);
        global_command = NULL;
        rc = -1;
        break;
      }
      if (global_command) cv_push(out, global_command);
      global_command = NULL;
    }
  } else {
    *jumped = 1;
    rc = -1;
  }
  memcpy(&top_level, &saved, sizeof saved);
  pop_stream();
  reset_parser();
  reset_readahead_token();
  EOF_Reached = 0;
  restore_input_line_state(ls);
  restore_parser_state(ps);
  xfree(ls);
  xfree(ps);
  global_command = oglobal;
  expand_aliases = oexp;
  line_number = oline;
  if (rc != 0) cv_free(out);
  return rc;
}

/* Find the end of a $( / <( / >( body that starts at base[start]. Returns a
 * malloc'd copy of the body text, sets *end to the index of the closing ')'. */
static char *safe_dolparen(char *base, int start, int *end, int *jumped) {
  sigjmp_buf saved;
  char *volatile r = NULL;
  int ind = start;
  int oexp = expand_aliases;
  memcpy(&saved, &top_level, sizeof saved);
  *jumped = 0;
  if (sigsetjmp(top_level, 0) == 0) {
    r = xparse_dolparen(base, base + start, &ind, SX_NOLONGJMP);
  } else {
    *jumped = 1;
    r = NULL;
    reset_parser();
    EOF_Reached = 0;
  }
  memcpy(&top_level, &saved, sizeof saved);
  expand_aliases = oexp;
  *end = ind;
  if (r && base[ind] != ')') {
    xfree(r);
    r = NULL;
  }
  return r;
}

/* ---- tree walk ---- */
static void cmd_json(buf *o, COMMAND *c, int depth);
static int too_deep = 0;
static void script_json(buf *o, char *src, int depth, const char *what);

static void subst_json(buf *o, const char *kind, char *text, int depth) {
  put(o, "{\"k\":", 5);
  jstr(o, kind);
  put(o, ",\"src\":", 7);
  jstr(o, text);
  put(o, ",", 1);
  script_json(o, text, depth + 1, "subst");
  put(o, "}", 1);
}

/* Scan word text for substitutions the way bash's word expansion would find
 * them, and parse each body. `dq` is the initial double-quote state (here-doc
 * bodies behave as if double-quoted). */
static void subs_json(buf *o, char *s, int dq, int depth) {
  int first = 1, i = 0;
  size_t n = strlen(s);
  put(o, "[", 1);
  while ((size_t)i < n) {
    char c = s[i];
    if (c == '\\') {
      i += 2;
      continue;
    }
    if (c == '\'' && !dq) {
      int ansi = i > 0 && s[i - 1] == '$';
      i++;
      while ((size_t)i < n && s[i] != '\'') {
        if (ansi && s[i] == '\\') i++;
        i++;
      }
      i++;
      continue;
    }
    if (c == '"') {
      dq = !dq;
      i++;
      continue;
    }
    if (c == '`') {
      /* Inside backquotes a backslash only quotes \ ` $ (and " when the
       * backquotes are themselves double-quoted). */
      buf t = {0};
      int j = i + 1;
      while ((size_t)j < n && s[j] != '`') {
        if (s[j] == '\\' && (size_t)j + 1 < n && (s[j + 1] == '\\' || s[j + 1] == '`' || s[j + 1] == '$' || (dq && s[j + 1] == '"'))) j++;
        put(&t, s + j, 1);
        j++;
      }
      if (!first) put(o, ",", 1);
      first = 0;
      subst_json(o, "`", t.b ? t.b : "", depth);
      free(t.b);
      i = j + 1;
      continue;
    }
    if ((c == '$' || ((c == '<' || c == '>') && !dq)) && s[i + 1] == '(') {
      if (c == '$' && s[i + 2] == '(') { /* $(( arithmetic: keep scanning inside */
        i += 3;
        continue;
      }
      int end, jumped;
      char *body = safe_dolparen(s, i + 2, &end, &jumped);
      if (!first) put(o, ",", 1);
      first = 0;
      char k[3] = {c, '(', 0};
      if (!body) {
        put(o, "{\"k\":", 5);
        jstr(o, k);
        puts_(o, ",\"ok\":false,\"error\":\"unterminated substitution\"}");
        break;
      }
      subst_json(o, k, body, depth);
      xfree(body);
      i = end + 1;
      continue;
    }
    i++;
  }
  put(o, "]", 1);
}

static int word_has_subst(const char *s) {
  return strchr(s, '`') || strstr(s, "$(") || strstr(s, "<(") || strstr(s, ">(");
}

static void word_json(buf *o, WORD_DESC *w, int depth) {
  if (!w) {
    puts_(o, "null");
    return;
  }
  put(o, "{\"w\":", 5);
  jstr(o, w->word);
  putf(o, ",\"f\":%ld", (long)w->flags);
  if (w->word && word_has_subst(w->word)) {
    put(o, ",\"subs\":", 8);
    subs_json(o, w->word, 0, depth);
  }
  put(o, "}", 1);
}

static void words_json(buf *o, WORD_LIST *l, int depth) {
  put(o, "[", 1);
  for (WORD_LIST *p = l; p; p = p->next) {
    word_json(o, p->word, depth);
    if (p->next) put(o, ",", 1);
  }
  put(o, "]", 1);
}

static const char *rinstr[] = {
    "r_output_direction", "r_input_direction", "r_inputa_direction", "r_appending_to",
    "r_reading_until", "r_reading_string", "r_duplicating_input", "r_duplicating_output",
    "r_deblank_reading_until", "r_close_this", "r_err_and_out", "r_input_output",
    "r_output_force", "r_duplicating_input_word", "r_duplicating_output_word",
    "r_move_input", "r_move_output", "r_move_input_word", "r_move_output_word",
    "r_append_err_and_out"};

static void redirs_json(buf *o, REDIRECT *r, int depth) {
  put(o, "[", 1);
  for (; r; r = r->next) {
    int ri = (int)r->instruction;
    put(o, "{\"i\":", 5);
    jstr(o, ri >= 0 && ri < (int)(sizeof rinstr / sizeof *rinstr) ? rinstr[ri] : "unknown");
    if (r->rflags & REDIR_VARASSIGN) {
      put(o, ",\"fdvar\":", 9);
      word_json(o, r->redirector.filename, depth);
    } else
      putf(o, ",\"fd\":%ld", (long)r->redirector.dest);
    switch (r->instruction) {
      case r_duplicating_input:
      case r_duplicating_output:
      case r_close_this:
      case r_move_input:
      case r_move_output:
        putf(o, ",\"dest\":%ld", (long)r->redirectee.dest);
        break;
      case r_reading_until:
      case r_deblank_reading_until: {
        WORD_DESC *b = r->redirectee.filename;
        int quoted = b && (b->flags & W_QUOTED);
        put(o, ",\"eof\":", 7);
        jstr(o, r->here_doc_eof);
        put(o, ",\"quoted\":", 10);
        puts_(o, quoted ? "true" : "false");
        put(o, ",\"body\":", 8);
        jstr(o, b ? b->word : "");
        if (b && b->word && !quoted && word_has_subst(b->word)) {
          put(o, ",\"subs\":", 8);
          subs_json(o, b->word, 1, depth);
        }
        break;
      }
      default:
        put(o, ",\"target\":", 10);
        word_json(o, r->redirectee.filename, depth);
    }
    put(o, "}", 1);
    if (r->next) put(o, ",", 1);
  }
  put(o, "]", 1);
}

static void cond_json(buf *o, COND_COM *c, int depth) {
  if (!c) {
    puts_(o, "null");
    return;
  }
  if (depth > max_depth) {
    too_deep = 1;
    puts_(o, "null");
    return;
  }
  static const char *ct[] = {"?", "and", "or", "unary", "binary", "term", "expr"};
  put(o, "{\"ct\":", 6);
  jstr(o, c->type >= 1 && c->type <= 6 ? ct[c->type] : "?");
  putf(o, ",\"flags\":%ld", (long)c->flags);
  if (c->op) {
    put(o, ",\"op\":", 6);
    word_json(o, c->op, depth);
  }
  put(o, ",\"l\":", 5);
  cond_json(o, c->left, depth + 1);
  put(o, ",\"r\":", 5);
  cond_json(o, c->right, depth + 1);
  put(o, "}", 1);
}

static const char *conn_op(int k) {
  if (k == ';') return ";";
  if (k == '&') return "&";
  if (k == '|') return "|";
  if (k == '\n') return ";";
  if (k == tok_and_and) return "&&";
  if (k == tok_or_or) return "||";
  return NULL;
}

/* In-order flatten of a connection subtree with an explicit stack. A child
 * connection with flags (`!`, `time`) stays a separate item. */
static void list_json(buf *o, COMMAND *c, int depth) {
  COMMAND **stack = NULL;
  size_t sn = 0, scap = 0;
  int first_item = 1;
  buf ops = {0};
  put(&ops, "[", 1);
  put(o, "{\"t\":\"list\"", 11);
  putf(o, ",\"flags\":%ld,\"items\":[", (long)c->flags);
  COMMAND *cur = c;
  int top = 1;
  int nops = 0;
  for (;;) {
    while (cur && cur->type == cm_connection && (top || cur->flags == 0)) {
      top = 0;
      if (sn == scap) {
        scap = scap ? scap * 2 : 64;
        stack = realloc(stack, scap * sizeof *stack);
        if (!stack) abort();
      }
      stack[sn++] = cur;
      cur = cur->value.Connection->first;
    }
    if (cur) {
      if (!first_item) put(o, ",", 1);
      first_item = 0;
      cmd_json(o, cur, depth + 1);
    }
    if (sn == 0) break;
    COMMAND *conn = stack[--sn];
    const char *op = conn_op(conn->value.Connection->connector);
    if (nops++) put(&ops, ",", 1);
    if (op)
      jstr(&ops, op);
    else
      putf(&ops, "\"tok%ld\"", (long)conn->value.Connection->connector);
    cur = conn->value.Connection->second;
    if (!cur) { /* trailing `&` or `;` with no second command */
      continue;
    }
  }
  put(&ops, "]", 1);
  put(o, "],\"ops\":", 8);
  put(o, ops.b, ops.n);
  put(o, "}", 1);
  free(ops.b);
  free(stack);
}

static void cmd_json(buf *o, COMMAND *c, int depth) {
  if (!c) {
    puts_(o, "null");
    return;
  }
  if (depth > max_depth) {
    too_deep = 1;
    puts_(o, "null");
    return;
  }
  if (c->type == cm_connection) {
    list_json(o, c, depth);
    return;
  }
  static const char *tn[] = {"for", "case", "while", "if", "simple", "select", "connection", "function", "until",
                             "group", "arith", "cond", "arith_for", "subshell", "coproc"};
  int t = (int)c->type;
  put(o, "{\"t\":", 5);
  jstr(o, t >= 0 && t <= cm_coproc ? tn[t] : "unknown");
  putf(o, ",\"flags\":%ld", (long)c->flags);
  if (c->redirects) {
    put(o, ",\"redirs\":", 10);
    redirs_json(o, c->redirects, depth);
  }
  switch (c->type) {
    case cm_simple:
      put(o, ",\"words\":", 9);
      words_json(o, c->value.Simple->words, depth);
      if (c->value.Simple->redirects) {
        put(o, ",\"sredirs\":", 11);
        redirs_json(o, c->value.Simple->redirects, depth);
      }
      break;
    case cm_for:
    case cm_select: {
      FOR_COM *f = c->value.For; /* SELECT_COM has the same layout */
      put(o, ",\"name\":", 8);
      word_json(o, f->name, depth);
      put(o, ",\"list\":", 8);
      words_json(o, f->map_list, depth);
      put(o, ",\"body\":", 8);
      cmd_json(o, f->action, depth + 1);
      break;
    }
    case cm_arith_for: {
      ARITH_FOR_COM *f = c->value.ArithFor;
      put(o, ",\"init\":", 8);
      words_json(o, f->init, depth);
      put(o, ",\"test\":", 8);
      words_json(o, f->test, depth);
      put(o, ",\"step\":", 8);
      words_json(o, f->step, depth);
      put(o, ",\"body\":", 8);
      cmd_json(o, f->action, depth + 1);
      break;
    }
    case cm_case: {
      CASE_COM *k = c->value.Case;
      put(o, ",\"word\":", 8);
      word_json(o, k->word, depth);
      put(o, ",\"clauses\":[", 12);
      for (PATTERN_LIST *p = k->clauses; p; p = p->next) {
        put(o, "{\"pats\":", 8);
        words_json(o, p->patterns, depth);
        putf(o, ",\"flags\":%ld,\"body\":", (long)p->flags);
        cmd_json(o, p->action, depth + 1);
        put(o, "}", 1);
        if (p->next) put(o, ",", 1);
      }
      put(o, "]", 1);
      break;
    }
    case cm_if: {
      IF_COM *f = c->value.If;
      put(o, ",\"test\":", 8);
      cmd_json(o, f->test, depth + 1);
      put(o, ",\"then\":", 8);
      cmd_json(o, f->true_case, depth + 1);
      put(o, ",\"else\":", 8);
      cmd_json(o, f->false_case, depth + 1);
      break;
    }
    case cm_while:
    case cm_until: {
      WHILE_COM *w = c->value.While;
      put(o, ",\"test\":", 8);
      cmd_json(o, w->test, depth + 1);
      put(o, ",\"body\":", 8);
      cmd_json(o, w->action, depth + 1);
      break;
    }
    case cm_group:
      put(o, ",\"body\":", 8);
      cmd_json(o, c->value.Group->command, depth + 1);
      break;
    case cm_subshell:
      put(o, ",\"body\":", 8);
      cmd_json(o, c->value.Subshell->command, depth + 1);
      break;
    case cm_arith:
      put(o, ",\"exp\":", 7);
      words_json(o, c->value.Arith->exp, depth);
      break;
    case cm_cond:
      put(o, ",\"cond\":", 8);
      cond_json(o, c->value.Cond, depth + 1);
      break;
    case cm_function_def:
      put(o, ",\"name\":", 8);
      word_json(o, c->value.Function_def->name, depth);
      put(o, ",\"body\":", 8);
      cmd_json(o, c->value.Function_def->command, depth + 1);
      break;
    case cm_coproc:
      put(o, ",\"name\":", 8);
      jstr(o, c->value.Coproc->name);
      put(o, ",\"body\":", 8);
      cmd_json(o, c->value.Coproc->command, depth + 1);
      break;
    default:
      break;
  }
  put(o, "}", 1);
}

/* Parse src and emit "ok":..,"ast"|"error". Emits the fields, not braces. */
static void script_json(buf *o, char *src, int depth, const char *what) {
  (void)what;
  if (depth > max_depth) {
    too_deep = 1;
    puts_(o, "\"ok\":false,\"error\":\"nesting too deep\"");
    return;
  }
  /* Blank input parses to NULL without error. */
  int blank = 1;
  for (char *p = src; *p; p++)
    if (*p != ' ' && *p != '\t' && *p != '\n') blank = 0;
  if (blank) {
    puts_(o, "\"ok\":true,\"ast\":null");
    return;
  }
  int jumped;
  cmdvec cv = {0};
  if (safe_parse(src, &cv, &jumped) != 0) {
    puts_(o, jumped ? "\"ok\":false,\"error\":\"syntax error (longjmp)\"" : "\"ok\":false,\"error\":\"syntax error\"");
    return;
  }
  puts_(o, "\"ok\":true,\"ast\":");
  if (cv.n == 0)
    puts_(o, "null");
  else if (cv.n == 1)
    cmd_json(o, cv.v[0], depth);
  else {
    /* Newline-separated top-level commands: same as `;`. */
    put(o, "{\"t\":\"list\",\"flags\":0,\"items\":[", 31);
    for (size_t i = 0; i < cv.n; i++) {
      if (i) put(o, ",", 1);
      cmd_json(o, cv.v[i], depth + 1);
    }
    put(o, "],\"ops\":[", 9);
    for (size_t i = 1; i < cv.n; i++) puts_(o, i > 1 ? ",\";\"" : "\";\"");
    put(o, "]}", 2);
  }
  cv_free(&cv);
}

/* ---- request handling ---- */
static char *slurp(FILE *f, size_t *len) {
  buf b = {0};
  char tmp[65536];
  size_t k;
  while ((k = fread(tmp, 1, sizeof tmp, f)) > 0) put(&b, tmp, k);
  *len = b.n;
  if (!b.b) {
    b.b = malloc(1);
    b.b[0] = 0;
  }
  return b.b;
}

/* stderr is pointed at a memfd while parsing, so bash's own diagnostics come
 * back in the JSON instead of interleaving with it. */
static void handle(char *src, size_t len, FILE *out) {
  buf o = {0};
  if (memchr(src, 0, len)) {
    puts_(&o, "{\"ok\":false,\"error\":\"NUL byte in input\"}");
  } else {
    int saved2 = dup(2);
    int mfd = memfd_create("ltk_ast_stderr", 0);
    if (mfd >= 0) dup2(mfd, 2);
    too_deep = 0;
    buf body = {0};
    script_json(&body, src, 0, "top");
    fflush(stderr);
    if (mfd >= 0) {
      dup2(saved2, 2);
    }
    close(saved2);
    char diag[2048] = {0};
    if (mfd >= 0) {
      ssize_t dn = pread(mfd, diag, sizeof diag - 1, 0);
      if (dn < 0) dn = 0;
      diag[dn] = 0;
      close(mfd);
    }
    put(&o, "{", 1);
    if (too_deep)
      puts_(&o, "\"ok\":false,\"error\":\"nesting too deep\"");
    else
      put(&o, body.b, body.n);
    if (diag[0]) {
      put(&o, ",\"diag\":", 8);
      jstr(&o, diag);
    }
    put(&o, "}", 1);
    free(body.b);
  }
  put(&o, "\n", 1);
  fwrite(o.b, 1, o.n, out);
  fflush(out);
  free(o.b);
}

int ltk_ast_builtin(WORD_LIST *list) {
  const char *opt = list && list->word ? list->word->word : NULL;
  if (opt && strcmp(opt, "-c") == 0) {
    if (!list->next) return EX_USAGE;
    char *s = strdup(list->next->word->word);
    handle(s, strlen(s), stdout);
    free(s);
    return EXECUTION_SUCCESS;
  }
  if (opt && strcmp(opt, "-s") == 0) {
    /* frames: "<len>\n<len bytes>" */
    for (;;) {
      char hdr[32];
      if (!fgets(hdr, sizeof hdr, stdin)) break;
      char *e;
      errno = 0;
      unsigned long n = strtoul(hdr, &e, 10);
      if (errno || e == hdr || *e != '\n' || n > (64ul << 20)) {
        fputs("{\"ok\":false,\"error\":\"bad frame\"}\n", stdout);
        fflush(stdout);
        return EXECUTION_FAILURE;
      }
      char *s = malloc(n + 1);
      if (fread(s, 1, n, stdin) != n) {
        free(s);
        break;
      }
      s[n] = 0;
      handle(s, n, stdout);
      free(s);
    }
    return EXECUTION_SUCCESS;
  }
  if (opt && strcmp(opt, "-v") == 0) {
    printf("{\"bash\":\"%s.%d\",\"and_and\":%d,\"or_or\":%d}\n", dist_version, patch_level, tok_and_and, tok_or_or);
    return EXECUTION_SUCCESS;
  }
  if (opt) return EX_USAGE;
  size_t n;
  char *s = slurp(stdin, &n);
  handle(s, n, stdout);
  free(s);
  return EXECUTION_SUCCESS;
}

/* Refuse to load into a bash whose structures we have not checked, then
 * calibrate the two connector token numbers by parsing known input and
 * checking the shape of the tree (a layout mismatch fails here, not later). */
int ltk_ast_builtin_load(char *name) {
  (void)name;
  if (strcmp(dist_version, "5.2") != 0) {
    fprintf(stderr, "ltk_ast: built for bash 5.2 COMMAND layout, this is bash %s.%d\n", dist_version, patch_level);
    return 0;
  }
  const char *env = getenv("LTK_AST_MAX_DEPTH");
  if (env && atoi(env) > 0) max_depth = atoi(env);
  int j;
  cmdvec cv = {0};
  char probe[] = "a && b";
  if (safe_parse(probe, &cv, &j) != 0 || cv.n != 1) {
    fprintf(stderr, "ltk_ast: calibration parse failed\n");
    cv_free(&cv);
    return 0;
  }
  COMMAND *c = cv.v[0];
  if (c->type != cm_connection || !c->value.Connection->first || c->value.Connection->first->type != cm_simple ||
      strcmp(c->value.Connection->first->value.Simple->words->word->word, "a") != 0) {
    fprintf(stderr, "ltk_ast: calibration parse failed; COMMAND layout mismatch?\n");
    cv_free(&cv);
    return 0;
  }
  tok_and_and = c->value.Connection->connector;
  cv_free(&cv);
  char probe2[] = "a || b";
  if (safe_parse(probe2, &cv, &j) != 0 || cv.n != 1 || cv.v[0]->type != cm_connection) {
    fprintf(stderr, "ltk_ast: calibration parse failed\n");
    return 0;
  }
  tok_or_or = cv.v[0]->value.Connection->connector;
  cv_free(&cv);
  char probe3[] = "x=1 y | { z; } >o\nw";
  int good = safe_parse(probe3, &cv, &j) == 0 && cv.n == 2;
  c = good ? cv.v[0] : NULL;
  good = good && c->type == cm_connection && c->value.Connection->connector == '|' &&
         c->value.Connection->first->type == cm_simple &&
         (c->value.Connection->first->value.Simple->words->word->flags & W_ASSIGNMENT) &&
         c->value.Connection->second->type == cm_group && c->value.Connection->second->redirects &&
         c->value.Connection->second->redirects->instruction == r_output_direction && cv.v[1]->type == cm_simple;
  cv_free(&cv);
  /* Every struct whose layout ever moved (SUBSHELL_COM gained `line` in
   * 5.0) or that the walk reads at an offset: check one of each. */
  char probe4[] = "( a )\nfor i in x; do b; done\ncase x in y) c;; esac\nf() { d; }";
#define SIMPLE_IS(cm, name) ((cm) && (cm)->type == cm_simple && strcmp((cm)->value.Simple->words->word->word, name) == 0)
  if (good && safe_parse(probe4, &cv, &j) == 0 && cv.n == 4) {
    good = cv.v[0]->type == cm_subshell && SIMPLE_IS(cv.v[0]->value.Subshell->command, "a") &&
           cv.v[1]->type == cm_for && strcmp(cv.v[1]->value.For->name->word, "i") == 0 &&
           strcmp(cv.v[1]->value.For->map_list->word->word, "x") == 0 && SIMPLE_IS(cv.v[1]->value.For->action, "b") &&
           cv.v[2]->type == cm_case && strcmp(cv.v[2]->value.Case->word->word, "x") == 0 &&
           strcmp(cv.v[2]->value.Case->clauses->patterns->word->word, "y") == 0 &&
           SIMPLE_IS(cv.v[2]->value.Case->clauses->action, "c") && cv.v[3]->type == cm_function_def &&
           strcmp(cv.v[3]->value.Function_def->name->word, "f") == 0 &&
           cv.v[3]->value.Function_def->command->type == cm_group &&
           SIMPLE_IS(cv.v[3]->value.Function_def->command->value.Group->command, "d");
  } else
    good = 0;
  cv_free(&cv);
  if (!good || tok_and_and == tok_or_or || tok_and_and < 256) {
    fprintf(stderr, "ltk_ast: calibration shape mismatch\n");
    return 0;
  }
  return 1;
}

char *ltk_ast_doc[] = {"Print bash's parse tree of a script as JSON, without executing it.", "",
                       "ltk_ast [-c STRING | -s | -v]; with no option, reads stdin.", (char *)NULL};

struct builtin ltk_ast_struct = {"ltk_ast", ltk_ast_builtin, BUILTIN_ENABLED, ltk_ast_doc, "ltk_ast [-c STRING | -s | -v]", 0};
