# Read an append-only acceptance trace without parsing its in-flight tail.
# Trace status fields are single-line strings; the CSV writer quotes commas/quotes.
function Read-C10TraceRows([string]$Path) {
    if (![IO.File]::Exists($Path)) {return}
    $stream=[IO.FileStream]::new($Path,[IO.FileMode]::Open,[IO.FileAccess]::Read,([IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete))
    $reader=$null
    try {
        $reader=[IO.StreamReader]::new($stream,[Text.Encoding]::UTF8,$true)
        $snapshot=$reader.ReadToEnd()
    } finally {
        if ($reader) {$reader.Dispose()}
        $stream.Dispose()
    }
    $last=$snapshot.LastIndexOf("`n")
    if ($last -lt 0) {return}
    $complete=$snapshot.Substring(0,$last+1)
    $header=$complete.Substring(0,$complete.IndexOf("`n")).TrimEnd("`r")
    $expected='record,seq,kind,elapsed_ms,phase,selected,request,target,point_x,point_y,latency_ms,input_seq,width,height,scale,status,display_x,display_y,display_z'
    if ($header -ne $expected) {throw 'Unrecognized complete acceptance trace header'}
    [uint64]$previous=0
    foreach ($row in @(ConvertFrom-Csv -InputObject $complete)) {
        [uint64]$sequence=0
        if (![uint64]::TryParse($row.seq,[ref]$sequence) -or $sequence -le $previous -or $row.record -notin @('state','event','frame') -or $row.phase -notin @('Idle','Dragging','Pending')) {
            throw 'Malformed complete acceptance trace record'
        }
        $previous=$sequence
        $row
    }
}
