//! The PowerShell program the frontend parses with, which Go ltk's pwsh
//! frontend runs, byte for byte (fixtures/go/parse-script.ps1 holds Go's).

/// Reads the target command from `$env:LTK_SRC`, parses it with PowerShell's
/// native parser (never executing it), and writes JSON describing every
/// command: `commands` (each an `argv` of `{k, v}` elements), `hasErrors`
/// and `errors`. The parser's errors are reported so a command PowerShell
/// could not parse surfaces as a parse error, instead of being matched
/// against whatever partial syntax tree the parser salvaged.
pub const PARSE_SCRIPT: &str = r####"
$ErrorActionPreference='Stop'
$src=$env:LTK_SRC
$t=$null;$e=$null
$ast=[System.Management.Automation.Language.Parser]::ParseInput($src,[ref]$t,[ref]$e)
$cmds=$ast.FindAll({param($n) $n -is [System.Management.Automation.Language.CommandAst]},$true)
$list=foreach($c in $cmds){
  $argv=foreach($el in $c.CommandElements){
    if($el -is [System.Management.Automation.Language.StringConstantExpressionAst]){@{k='lit';v=$el.Value}}
    elseif($el -is [System.Management.Automation.Language.CommandParameterAst]){@{k='param';v=('-'+$el.ParameterName)}}
    else{@{k='dyn';v=$el.Extent.Text}}
  }
  @{argv=@($argv)}
}
$errs=foreach($pe in $e){$pe.Message}
@{commands=@($list);hasErrors=($null -ne $e -and $e.Count -gt 0);errors=@($errs)}|ConvertTo-Json -Depth 8 -Compress
"####;
