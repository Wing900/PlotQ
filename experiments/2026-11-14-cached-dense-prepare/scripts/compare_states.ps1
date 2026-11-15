# Compare captured state images across arms.
#
# Usage:
#   powershell -File scripts/compare_states.ps1 -Scene cached-n5000-transparent-dense -Dirs "a;b"
#
# Prints the sha256 of each state image, whether state-a and state-a2 agree
# within one directory, and whether every directory's state-a agrees.

param(
    [Parameter(Mandatory = $true)][string]$Scene,
    [Parameter(Mandatory = $true)][string]$Dirs
)

$rows = @()
foreach ($dir in ($Dirs -split ';')) {
    $dir = $dir.Trim()
    if ($dir.Length -eq 0) { continue }
    $files = Get-ChildItem -Path (Join-Path $dir 'images') -Filter "$Scene.*.state-*.png" |
        Sort-Object Name
    foreach ($file in $files) {
        $rows += [pscustomobject]@{
            dir  = $dir
            name = $file.Name
            sha  = (Get-FileHash -Path $file.FullName -Algorithm SHA256).Hash
        }
    }
}
$rows | Format-Table -AutoSize

$byDir = $rows | Group-Object dir
foreach ($group in $byDir) {
    $a = $group.Group | Where-Object { $_.name -like '*.state-a.png' } | Select-Object -First 1
    $a2 = $group.Group | Where-Object { $_.name -like '*.state-a2.png' } | Select-Object -First 1
    if ($null -ne $a -and $null -ne $a2) {
        $ok = $a.sha -eq $a2.sha
        Write-Output ("{0}: state-a == state-a2 -> {1}" -f $group.Name, $ok)
    }
}

$first = @($byDir | ForEach-Object {
    $_.Group | Where-Object { $_.name -like '*.state-a.png' } | Select-Object -First 1
})
if ($first.Count -gt 1) {
    $reference = $first[0].sha
    $agree = $true
    foreach ($item in $first) {
        if ($item.sha -ne $reference) { $agree = $false }
    }
    Write-Output ("arms agree on state-a -> {0}" -f $agree)
}
