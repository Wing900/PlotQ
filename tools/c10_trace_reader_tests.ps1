$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'c10_trace_reader.ps1')
$dir=Join-Path ([IO.Path]::GetTempPath()) ('c10-reader-'+[guid]::NewGuid())
[IO.Directory]::CreateDirectory($dir) | Out-Null
$path=Join-Path $dir 'trace.csv'
$header='record,seq,kind,elapsed_ms,phase,selected,request,target,point_x,point_y,latency_ms,input_seq,width,height,scale,status,display_x,display_y,display_z'
$row1='event,1,press,1.0,Dragging,41,1,41,310,350,,,960,720,1.5,"Preview",0,0,0'
$row2='event,2,release,2.0,Pending,41,1,41,310,350,,,960,720,1.5,"Pending, ""确认""",0,0,0'
function Assert-Throws([scriptblock]$Body) {
    $failed=$false
    try { & $Body | Out-Null } catch {$failed=$true}
    if (!$failed) {throw 'Expected malformed complete trace to fail'}
}
try {
    if (@(Read-C10TraceRows $path).Count -ne 0) {throw 'Missing file yielded rows'}
    foreach ($ending in @("`n","`r`n")) {
        $prefix1=$header+$ending+$row1+$ending
        $text=$prefix1+$row2+$ending
        $bytes=[Text.Encoding]::UTF8.GetBytes($text)
        $firstEnd=[Text.Encoding]::UTF8.GetByteCount($prefix1)
        for ($i=0;$i -le $bytes.Length;$i++) {
            $prefix=[byte[]]::new($i)
            [Array]::Copy($bytes,$prefix,$i)
            [IO.File]::WriteAllBytes($path,$prefix)
            $rows=@(Read-C10TraceRows $path)
            $expected=if ($i -lt $firstEnd) {0} elseif ($i -lt $bytes.Length) {1} else {2}
            if ($rows.Count -ne $expected) {throw "Prefix $i expected $expected rows, got $($rows.Count)"}
            if ($rows.Count -gt 0 -and $rows[0].seq -ne '1') {throw 'First row shifted'}
            if ($rows.Count -eq 2 -and ($rows[1].seq -ne '2' -or $rows[1].status -ne 'Pending, "确认"')) {throw 'Quoted/UTF8 row shifted'}
        }
    }
    [IO.File]::WriteAllText($path,$header+"`n"+$row1.Replace('event,1,','event,Pending,')+"`n")
    Assert-Throws {Read-C10TraceRows $path}
    [IO.File]::WriteAllText($path,'bad,header'+"`n"+$row1+"`n")
    Assert-Throws {Read-C10TraceRows $path}
    'PASS: every byte prefix (LF/CRLF), UTF8/CSV quoting, missing file, malformed complete records'
} finally {
    [IO.Directory]::Delete($dir,$true)
}
