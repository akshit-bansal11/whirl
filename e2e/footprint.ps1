# Installed size, and private and total working set of a whole process tree. Dot-source it.
function Show-Footprint([string]$Name, [int]$RootId) {
  $all = @(Get-CimInstance Win32_Process)
  $tree = @($all | Where-Object ProcessId -eq $RootId)
  for ($n = 0; $n -lt $tree.Count; $n++) {
    $parent = $tree[$n]
    $tree += @($all | Where-Object { $_.ParentProcessId -eq $parent.ProcessId -and $_.CreationDate -ge $parent.CreationDate })
  }
  $perf = @{}
  Get-CimInstance Win32_PerfRawData_PerfProc_Process | ForEach-Object { $perf[[int]$_.IDProcess] = $_ }
  $private = 0; $total = 0
  Write-Host "$Name memory (MB, private working set / total working set)"
  foreach ($p in $tree) {
    $m = $perf[[int]$p.ProcessId]
    $private += $m.WorkingSetPrivate; $total += $m.WorkingSet
    $kind = if ($p.CommandLine -match '--type=([a-z-]+)') { $Matches[1] } else { 'main' }
    Write-Host ('  {0} {1} {2}: {3:N1} / {4:N1}' -f $p.Name, $p.ProcessId, $kind, ($m.WorkingSetPrivate / 1MB), ($m.WorkingSet / 1MB))
  }
  Write-Host ('  sum of {0} processes: {1:N1} / {2:N1}' -f $tree.Count, ($private / 1MB), ($total / 1MB))
}

function Show-Size([string]$Name, [string]$Path) {
  $size = (Get-ChildItem -LiteralPath $Path -Recurse -File | Measure-Object Length -Sum).Sum
  Write-Host ('{0}: {1:N1} MB ({2} bytes)' -f $Name, ($size / 1MB), $size)
}
