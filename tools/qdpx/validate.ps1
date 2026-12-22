# Checks REFI-QDA projects (.qdpx or .qde) against the standard's own schema with the validator in Windows.
#   powershell -ExecutionPolicy Bypass -File tools\qdpx\validate.ps1 file1.qdpx file2.qdpx
param([Parameter(Mandatory = $true, ValueFromRemainingArguments = $true)][string[]]$Files)
Add-Type -AssemblyName System.IO.Compression.FileSystem
$set = New-Object System.Xml.Schema.XmlSchemaSet
[void]$set.Add('urn:QDA-XML:project:1.0', (Join-Path $PSScriptRoot 'Project.xsd'))
$set.Compile()
$bad = 0
foreach ($f in $Files) {
    $errors = New-Object System.Collections.Generic.List[string]
    $s = New-Object System.Xml.XmlReaderSettings
    $s.ValidationType = 'Schema'
    $s.Schemas = $set
    $s.ValidationFlags = 'ReportValidationWarnings'
    $s.add_ValidationEventHandler({ param($a, $e) $errors.Add("line $($e.Exception.LineNumber): $($e.Message)") })
    $zip = $null
    try {
        if ($f -like '*.qdpx') {
            $zip = [System.IO.Compression.ZipFile]::OpenRead($f)
            $in = $zip.GetEntry('project.qde').Open()
        } else { $in = [System.IO.File]::OpenRead($f) }
        $r = [System.Xml.XmlReader]::Create($in, $s)
        while ($r.Read()) { }
        $r.Close()
    } catch { $errors.Add("not readable: $($_.Exception.Message)") }
    if ($zip) { $zip.Dispose() }
    if ($errors.Count) { $bad++; "INVALID $f"; $errors | Select-Object -First 8 } else { "VALID $f" }
}
exit $bad
