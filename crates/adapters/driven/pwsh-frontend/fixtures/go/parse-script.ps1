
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
