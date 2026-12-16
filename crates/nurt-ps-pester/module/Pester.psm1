# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           crates/nurt-ps-pester/module/Pester.psm1
# Responsibility:   Subset of the Pester 5 test framework: blocks, assertions, mocks and the runner.
# Dependencies:     none
# Author:           Danaco Official
# Version:          0.1.12, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl

# The module runs each test file in one pass: Describe and Context execute
# their script block at once, It runs its block at once with the fixtures of
# the enclosing blocks, and results are collected in the state of the current
# run. Script blocks of a test file are invoked from this module, so values
# that must reach them (test case data, $TestDrive, parameters of a mocked
# command) are set as global variables for the time of the call and restored
# afterwards.

$script:Run = $null
$script:FrameCounter = 0
$script:ItCounter = 0
$script:Mocks = @{}
$script:SkipMarker = 'PESTER_ITRESULT:'
$script:CommonParameters = @(
    'Verbose', 'Debug', 'ErrorAction', 'WarningAction', 'InformationAction',
    'ErrorVariable', 'WarningVariable', 'InformationVariable', 'OutVariable',
    'OutBuffer', 'PipelineVariable', 'WhatIf', 'Confirm', 'ProgressAction'
)
$script:OutputLevels = @{ None = 0; Minimal = 1; Normal = 2; Detailed = 3; Diagnostic = 4 }
$script:ReservedVariables = @(
    '_', 'args', 'input', 'this', 'PSItem', 'PSCmdlet', 'MyInvocation', 'PSBoundParameters',
    'PSScriptRoot', 'PSCommandPath', '?', 'null', 'true', 'false', 'Error', 'matches',
    'foreach', 'switch', 'LASTEXITCODE', 'StackTrace', 'reserved'
)

# ---------------------------------------------------------------------------
# State
# ---------------------------------------------------------------------------

function New-PesterRun {
    param(
        [string[]] $Tag,
        [string[]] $ExcludeTag,
        [string] $Output
    )
    $level = $script:OutputLevels[$Output]
    if ($null -eq $level) { $level = 2 }
    return @{
        Tag = @($Tag | Where-Object { $_ })
        ExcludeTag = @($ExcludeTag | Where-Object { $_ })
        OutputLevel = $level
        Results = [System.Collections.ArrayList]::new()
        Calls = [System.Collections.ArrayList]::new()
        Current = $null
        Scope = $null
        CurrentItId = 0
        Root = $null
    }
}

function Get-PesterRun {
    if ($null -eq $script:Run) {
        $script:Run = New-PesterRun -Tag @() -ExcludeTag @() -Output 'None'
    }
    return $script:Run
}

function New-Scope {
    param([string] $Kind, [string] $Name, $Parent, [string[]] $Tag, [bool] $Skip)
    $script:FrameCounter++
    $path = $Name
    if ($null -ne $Parent -and $Parent.Path) { $path = $Parent.Path + ' > ' + $Name }
    $tags = [System.Collections.ArrayList]::new()
    if ($null -ne $Parent) {
        foreach ($inherited in $Parent.Tags) { [void] $tags.Add($inherited) }
    }
    foreach ($own in @($Tag | Where-Object { $_ })) { [void] $tags.Add($own) }
    $skipped = $Skip
    if ($null -ne $Parent -and $Parent.Skip) { $skipped = $true }
    $depth = 0
    if ($null -ne $Parent) { $depth = $Parent.Depth + 1 }
    return @{
        Id = $script:FrameCounter
        Kind = $Kind
        Name = $Name
        Parent = $Parent
        Path = $path
        Depth = $depth
        Tags = $tags
        Skip = $skipped
        BeforeEach = [System.Collections.ArrayList]::new()
        AfterEach = [System.Collections.ArrayList]::new()
        AfterAll = [System.Collections.ArrayList]::new()
        Mocks = [System.Collections.ArrayList]::new()
        Promoted = [System.Collections.ArrayList]::new()
        OwnsTestDrive = $false
        TestDrivePath = $null
        SavedTestDrive = $null
        HadTestDrive = $false
    }
}

function Get-RootScope {
    param($Run)
    if ($null -eq $Run.Root) {
        $Run.Root = New-Scope -Kind 'Root' -Name '' -Parent $null -Tag @() -Skip $false
    }
    return $Run.Root
}

# ---------------------------------------------------------------------------
# Variables handed to script blocks
# ---------------------------------------------------------------------------

function Push-GlobalVariable {
    param([System.Collections.IDictionary] $Variables)
    $saved = [System.Collections.ArrayList]::new()
    foreach ($key in @($Variables.Keys)) {
        $name = [string] $key
        $existing = Get-Variable -Name $name -Scope Global -ErrorAction SilentlyContinue
        $exists = $null -ne $existing
        $previous = $null
        if ($exists) { $previous = $existing.Value }
        [void] $saved.Add(@{ Kind = 'Variable'; Name = $name; Exists = $exists; Value = $previous })
        Set-Variable -Name $name -Value $Variables[$key] -Scope Global -Force
    }
    return , $saved
}

function Pop-GlobalVariable {
    param($Saved)
    if ($null -eq $Saved) { return }
    for ($index = $Saved.Count - 1; $index -ge 0; $index--) {
        $entry = $Saved[$index]
        if ($entry.Kind -eq 'Function') {
            if ($entry.Exists) {
                Invoke-Expression ('function global:' + $entry.Name + ' { ' + $entry.Value.ToString() + ' }')
            } else {
                Remove-Item -Path ('Function:\' + $entry.Name) -ErrorAction SilentlyContinue
            }
        } elseif ($entry.Exists) {
            Set-Variable -Name $entry.Name -Value $entry.Value -Scope Global -Force
        } else {
            Remove-Variable -Name $entry.Name -Scope Global -Force -ErrorAction SilentlyContinue
        }
    }
}

function Get-DeclaredParameterName {
    param([scriptblock] $Block)
    try {
        $paramBlock = $Block.Ast.ParamBlock
        if ($null -ne $paramBlock) {
            return @($paramBlock.Parameters | ForEach-Object { $_.Name.VariablePath.UserPath })
        }
    } catch {
        return @()
    }
    return @()
}

function Invoke-WithData {
    param([scriptblock] $Block, $Data, [bool] $HasData)
    if (-not $HasData) {
        $null = & $Block
        return
    }
    if ($Data -is [System.Collections.IDictionary]) {
        $variables = @{}
        foreach ($key in $Data.Keys) { $variables[[string] $key] = $Data[$key] }
        $saved = Push-GlobalVariable -Variables $variables
        try {
            $declared = Get-DeclaredParameterName -Block $Block
            $arguments = @{}
            foreach ($name in $declared) {
                if ($variables.ContainsKey($name)) { $arguments[$name] = $variables[$name] }
            }
            if ($arguments.Count -gt 0) {
                $null = & $Block @arguments
            } else {
                $null = & $Block
            }
        } finally {
            Pop-GlobalVariable -Saved $saved
        }
        return
    }
    $saved = Push-GlobalVariable -Variables @{ '_' = $Data; 'PSItem' = $Data }
    try {
        $null = & $Block $Data
    } finally {
        Pop-GlobalVariable -Saved $saved
    }
}

function Format-NameValue {
    param($Value)
    if ($null -eq $Value) { return '$null' }
    if ($Value -is [string]) { return $Value }
    if ($Value -is [System.Collections.IList]) {
        $items = @($Value | ForEach-Object { Format-NameValue $_ })
        return '@(' + ($items -join ', ') + ')'
    }
    return [string] $Value
}

function Expand-TestName {
    param([string] $Name, $Data, [bool] $HasData)
    if (-not $HasData) { return $Name }
    if ($Data -is [System.Collections.IDictionary]) {
        $result = $Name
        foreach ($key in $Data.Keys) {
            $result = $result.Replace("<$key>", (Format-NameValue $Data[$key]))
        }
        return $result
    }
    return $Name.Replace('<_>', (Format-NameValue $Data))
}

# ---------------------------------------------------------------------------
# Output
# ---------------------------------------------------------------------------

function Write-PesterLine {
    param($Run, [int] $Level, [string] $Text, [string] $Color)
    if ($Run.OutputLevel -lt $Level) { return }
    if ($Color) {
        Write-Host $Text -ForegroundColor $Color
    } else {
        Write-Host $Text
    }
}

# ---------------------------------------------------------------------------
# Results
# ---------------------------------------------------------------------------

function Add-TestResult {
    param($Run, [string] $Name, [string] $Path, [string] $Result, [int] $Duration, [string] $ErrorMessage, [string] $Reason, $Tag, [string] $Kind)
    $entry = [pscustomobject] @{
        Name = $Name
        Path = $Path
        Result = $Result
        Kind = $Kind
        Duration = $Duration
        ErrorMessage = $ErrorMessage
        SkipReason = $Reason
        Tag = @($Tag)
    }
    [void] $Run.Results.Add($entry)
    return $entry
}

function Write-TestResult {
    param($Run, $Entry, [int] $Depth)
    $indent = '  ' * ($Depth + 1)
    switch ($Entry.Result) {
        'Passed' { Write-PesterLine $Run 2 ("$indent[+] $($Entry.Name) $($Entry.Duration)ms") 'Green' }
        'Skipped' {
            $text = "$indent[!] $($Entry.Name), is skipped"
            if ($Entry.SkipReason) { $text += ': ' + $Entry.SkipReason }
            Write-PesterLine $Run 2 $text 'Yellow'
        }
        'Failed' {
            Write-PesterLine $Run 1 ("$indent[-] $($Entry.Name) $($Entry.Duration)ms") 'Red'
            foreach ($line in ([string] $Entry.ErrorMessage -split "`r?`n")) {
                Write-PesterLine $Run 1 ("$indent    $line") 'Red'
            }
        }
    }
}

# ---------------------------------------------------------------------------
# Test drive
# ---------------------------------------------------------------------------

function Enter-TestDrive {
    param($Scope)
    $path = Join-Path ([System.IO.Path]::GetTempPath()) ('pester-' + [guid]::NewGuid().ToString('N'))
    $null = New-Item -ItemType Directory -Path $path -Force
    $existing = Get-Variable -Name TestDrive -Scope Global -ErrorAction SilentlyContinue
    $Scope.HadTestDrive = $null -ne $existing
    if ($Scope.HadTestDrive) { $Scope.SavedTestDrive = $existing.Value }
    $Scope.OwnsTestDrive = $true
    $Scope.TestDrivePath = $path
    Set-Variable -Name TestDrive -Value $path -Scope Global -Force
}

function Exit-TestDrive {
    param($Scope)
    if (-not $Scope.OwnsTestDrive) { return }
    if (Test-Path -LiteralPath $Scope.TestDrivePath) {
        Remove-Item -LiteralPath $Scope.TestDrivePath -Recurse -Force -ErrorAction SilentlyContinue
    }
    if ($Scope.HadTestDrive) {
        Set-Variable -Name TestDrive -Value $Scope.SavedTestDrive -Scope Global -Force
    } else {
        Remove-Variable -Name TestDrive -Scope Global -Force -ErrorAction SilentlyContinue
    }
}

# ---------------------------------------------------------------------------
# Fixture blocks
# ---------------------------------------------------------------------------

# Runs a fixture block in the scope of this function and promotes what the
# block defines (variables and functions) to the global scope, where the It
# blocks and later fixtures find it. The promoted names are restored when the
# block of the scope ends.
function Invoke-FixtureBlock {
    param([scriptblock] $Block, $Scope)
    $knownVariables = @{}
    foreach ($existingVariable in @(Get-Variable -Scope Local -ErrorAction SilentlyContinue)) {
        $knownVariables[$existingVariable.Name] = $true
    }
    foreach ($reserved in $script:ReservedVariables) { $knownVariables[$reserved] = $true }
    foreach ($internal in @('knownVariables', 'existingVariable', 'reserved', 'knownFunctions', 'existingFunction', 'internal', 'created', 'createdFunction', 'previousFunction', 'previousVariable', 'promotedVariable')) {
        $knownVariables[$internal] = $true
    }
    $knownFunctions = @{}
    foreach ($existingFunction in @(Get-ChildItem -Path 'Function:')) {
        $knownFunctions[$existingFunction.Name] = $true
    }
    . $Block
    foreach ($created in @(Get-Variable -Scope Local -ErrorAction SilentlyContinue)) {
        if ($knownVariables.ContainsKey($created.Name)) { continue }
        $previousVariable = Get-Variable -Name $created.Name -Scope Global -ErrorAction SilentlyContinue
        $promotedVariable = @{
            Kind = 'Variable'
            Name = $created.Name
            Exists = ($null -ne $previousVariable)
            Value = $(if ($null -ne $previousVariable) { $previousVariable.Value } else { $null })
        }
        [void] $Scope.Promoted.Add($promotedVariable)
        Set-Variable -Name $created.Name -Value $created.Value -Scope Global -Force
    }
    foreach ($createdFunction in @(Get-ChildItem -Path 'Function:')) {
        if ($knownFunctions.ContainsKey($createdFunction.Name)) { continue }
        $previousFunction = Get-Item -Path ('Function:\' + $createdFunction.Name) -ErrorAction SilentlyContinue
        [void] $Scope.Promoted.Add(@{
            Kind = 'Function'
            Name = $createdFunction.Name
            Exists = $false
            Value = $null
        })
        Invoke-Expression ('function global:' + $createdFunction.Name + ' { ' + $createdFunction.ScriptBlock.ToString() + ' }')
    }
}

function Get-FixtureScope {
    $run = Get-PesterRun
    if ($null -ne $run.Current) { return $run.Current }
    return Get-RootScope -Run $run
}

function BeforeAll {
    [CmdletBinding()]
    param([Parameter(Mandatory, Position = 0)] [scriptblock] $Scriptblock)
    Invoke-FixtureBlock -Block $Scriptblock -Scope (Get-FixtureScope)
}

function BeforeDiscovery {
    [CmdletBinding()]
    param([Parameter(Mandatory, Position = 0)] [scriptblock] $ScriptBlock)
    Invoke-FixtureBlock -Block $ScriptBlock -Scope (Get-FixtureScope)
}

function AfterAll {
    [CmdletBinding()]
    param([Parameter(Mandatory, Position = 0)] [scriptblock] $Scriptblock)
    [void] (Get-FixtureScope).AfterAll.Add($Scriptblock)
}

function BeforeEach {
    [CmdletBinding()]
    param([Parameter(Mandatory, Position = 0)] [scriptblock] $Scriptblock)
    [void] (Get-FixtureScope).BeforeEach.Add($Scriptblock)
}

function AfterEach {
    [CmdletBinding()]
    param([Parameter(Mandatory, Position = 0)] [scriptblock] $Scriptblock)
    [void] (Get-FixtureScope).AfterEach.Add($Scriptblock)
}

# ---------------------------------------------------------------------------
# Describe and Context
# ---------------------------------------------------------------------------

function Invoke-TestBlock {
    param(
        [string] $Kind,
        [string] $Name,
        [scriptblock] $Fixture,
        [string[]] $Tag,
        [bool] $Skip,
        [object[]] $ForEach,
        [bool] $HasForEach
    )
    if ($HasForEach) {
        foreach ($item in $ForEach) {
            Invoke-TestBlockOnce -Kind $Kind -Name (Expand-TestName $Name $item $true) -Fixture $Fixture -Tag $Tag -Skip $Skip -Data $item -HasData $true
        }
        return
    }
    Invoke-TestBlockOnce -Kind $Kind -Name $Name -Fixture $Fixture -Tag $Tag -Skip $Skip -Data $null -HasData $false
}

function Invoke-TestBlockOnce {
    param([string] $Kind, [string] $Name, [scriptblock] $Fixture, [string[]] $Tag, [bool] $Skip, $Data, [bool] $HasData)
    $run = Get-PesterRun
    $parent = $run.Current
    $scope = New-Scope -Kind $Kind -Name $Name -Parent $parent -Tag $Tag -Skip $Skip
    $previousScope = $run.Scope
    $run.Current = $scope
    $run.Scope = $scope
    if ($null -eq $parent -and -not $scope.OwnsTestDrive) { Enter-TestDrive -Scope $scope }
    Write-PesterLine $run 2 ('  ' * $scope.Depth + $(if ($Kind -eq 'Describe') { 'Describing ' } else { 'Context ' }) + $Name) 'Cyan'
    $saved = $null
    if ($HasData -and $Data -is [System.Collections.IDictionary]) {
        $variables = @{}
        foreach ($key in $Data.Keys) { $variables[[string] $key] = $Data[$key] }
        $saved = Push-GlobalVariable -Variables $variables
    }
    try {
        try {
            if ($HasData -and $Data -isnot [System.Collections.IDictionary]) {
                $null = & $Fixture $Data
            } else {
                $null = & $Fixture
            }
        } catch {
            $message = $_.Exception.Message
            $entry = Add-TestResult -Run $run -Name $Name -Path $scope.Path -Result 'Failed' -Duration 0 -ErrorMessage $message -Reason '' -Tag $scope.Tags -Kind 'Block'
            Write-TestResult -Run $run -Entry $entry -Depth $scope.Depth
        }
        foreach ($block in $scope.AfterAll) {
            try {
                Invoke-FixtureBlock -Block $block -Scope $scope
            } catch {
                $entry = Add-TestResult -Run $run -Name "$Name (AfterAll)" -Path $scope.Path -Result 'Failed' -Duration 0 -ErrorMessage $_.Exception.Message -Reason '' -Tag $scope.Tags -Kind 'Block'
                Write-TestResult -Run $run -Entry $entry -Depth $scope.Depth
            }
        }
    } finally {
        Remove-ScopeMock -Scope $scope
        Pop-GlobalVariable -Saved $scope.Promoted
        Pop-GlobalVariable -Saved $saved
        Exit-TestDrive -Scope $scope
        $run.Current = $parent
        $run.Scope = $previousScope
    }
}

function Describe {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory, Position = 0)] [string] $Name,
        [Parameter(Position = 1)] [scriptblock] $Fixture = {},
        [string[]] $Tag,
        [switch] $Skip,
        [object[]] $ForEach
    )
    Invoke-TestBlock -Kind 'Describe' -Name $Name -Fixture $Fixture -Tag $Tag -Skip ([bool] $Skip) -ForEach $ForEach -HasForEach $PSBoundParameters.ContainsKey('ForEach')
}

function Context {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory, Position = 0)] [string] $Name,
        [Parameter(Position = 1)] [scriptblock] $Fixture = {},
        [string[]] $Tag,
        [switch] $Skip,
        [object[]] $ForEach
    )
    Invoke-TestBlock -Kind 'Context' -Name $Name -Fixture $Fixture -Tag $Tag -Skip ([bool] $Skip) -ForEach $ForEach -HasForEach $PSBoundParameters.ContainsKey('ForEach')
}

# ---------------------------------------------------------------------------
# It
# ---------------------------------------------------------------------------

function Test-TagSelected {
    param($Run, $Tags)
    foreach ($excluded in $Run.ExcludeTag) {
        if (@($Tags) -contains $excluded) { return $false }
    }
    if ($Run.Tag.Count -eq 0) { return $true }
    foreach ($wanted in $Run.Tag) {
        if (@($Tags) -contains $wanted) { return $true }
    }
    return $false
}

function Invoke-ItOnce {
    param([string] $Name, [scriptblock] $Test, [bool] $HasTest, [string[]] $Tag, [bool] $Skip, $Data, [bool] $HasData)
    $run = Get-PesterRun
    $scope = Get-FixtureScope
    $tags = [System.Collections.ArrayList]::new()
    foreach ($inherited in $scope.Tags) { [void] $tags.Add($inherited) }
    foreach ($own in @($Tag | Where-Object { $_ })) { [void] $tags.Add($own) }
    $path = $Name
    if ($scope.Path) { $path = $scope.Path + ' > ' + $Name }
    $depth = $scope.Depth + 1

    if (-not (Test-TagSelected -Run $run -Tags $tags)) {
        [void] (Add-TestResult -Run $run -Name $Name -Path $path -Result 'NotRun' -Duration 0 -ErrorMessage '' -Reason '' -Tag $tags -Kind 'Test')
        return
    }
    if ($Skip -or $scope.Skip -or -not $HasTest) {
        $entry = Add-TestResult -Run $run -Name $Name -Path $path -Result 'Skipped' -Duration 0 -ErrorMessage '' -Reason '' -Tag $tags -Kind 'Test'
        Write-TestResult -Run $run -Entry $entry -Depth $depth
        return
    }

    $script:ItCounter++
    $itScope = New-Scope -Kind 'It' -Name $Name -Parent $scope -Tag @() -Skip $false
    $previousScope = $run.Scope
    $previousIt = $run.CurrentItId
    $run.Scope = $itScope
    $run.CurrentItId = $script:ItCounter
    $watch = [System.Diagnostics.Stopwatch]::StartNew()
    $result = 'Passed'
    $message = ''
    $reason = ''
    try {
        $chain = [System.Collections.ArrayList]::new()
        $cursor = $scope
        while ($null -ne $cursor) {
            $chain.Insert(0, $cursor)
            $cursor = $cursor.Parent
        }
        foreach ($level in $chain) {
            foreach ($block in $level.BeforeEach) { Invoke-FixtureBlock -Block $block -Scope $level }
        }
        Invoke-WithData -Block $Test -Data $Data -HasData $HasData
    } catch {
        $text = $_.Exception.Message
        if ($text.StartsWith($script:SkipMarker)) {
            $result = 'Skipped'
            $reason = $text.Substring($script:SkipMarker.Length)
        } else {
            $result = 'Failed'
            $message = $text
        }
    } finally {
        $chain = [System.Collections.ArrayList]::new()
        $cursor = $scope
        while ($null -ne $cursor) {
            [void] $chain.Add($cursor)
            $cursor = $cursor.Parent
        }
        foreach ($level in $chain) {
            foreach ($block in $level.AfterEach) {
                try {
                    Invoke-FixtureBlock -Block $block -Scope $level
                } catch {
                    if ($result -ne 'Failed') {
                        $result = 'Failed'
                        $message = $_.Exception.Message
                    }
                }
            }
        }
        Remove-ScopeMock -Scope $itScope
        $run.Scope = $previousScope
        $run.CurrentItId = $previousIt
    }
    $watch.Stop()
    $entry = Add-TestResult -Run $run -Name $Name -Path $path -Result $result -Duration ([int] $watch.Elapsed.TotalMilliseconds) -ErrorMessage $message -Reason $reason -Tag $tags -Kind 'Test'
    Write-TestResult -Run $run -Entry $entry -Depth $depth
}

function It {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory, Position = 0)] [string] $Name,
        [Parameter(Position = 1)] [scriptblock] $Test,
        [object[]] $TestCases,
        [object[]] $ForEach,
        [string[]] $Tag,
        [switch] $Skip
    )
    $hasTest = $PSBoundParameters.ContainsKey('Test')
    $cases = $null
    $hasCases = $false
    if ($PSBoundParameters.ContainsKey('TestCases')) {
        $cases = $TestCases
        $hasCases = $true
    } elseif ($PSBoundParameters.ContainsKey('ForEach')) {
        $cases = $ForEach
        $hasCases = $true
    }
    if ($hasCases) {
        foreach ($case in $cases) {
            Invoke-ItOnce -Name (Expand-TestName $Name $case $true) -Test $Test -HasTest $hasTest -Tag $Tag -Skip ([bool] $Skip) -Data $case -HasData $true
        }
        return
    }
    Invoke-ItOnce -Name $Name -Test $Test -HasTest $hasTest -Tag $Tag -Skip ([bool] $Skip) -Data $null -HasData $false
}

function Set-ItResult {
    [CmdletBinding()]
    param(
        [switch] $Inconclusive,
        [switch] $Pending,
        [switch] $Skipped,
        [string] $Because
    )
    if (-not ($Inconclusive -or $Pending -or $Skipped)) {
        throw 'Set-ItResult requires one of the switches -Inconclusive, -Pending or -Skipped.'
    }
    throw ($script:SkipMarker + $Because)
}

# ---------------------------------------------------------------------------
# Should
# ---------------------------------------------------------------------------

function Format-ShouldValue {
    param($Value)
    if ($null -eq $Value) { return '$null' }
    if ($Value -is [string]) { return "'" + $Value + "'" }
    if ($Value -is [bool]) { if ($Value) { return '$true' } else { return '$false' } }
    if ($Value -is [scriptblock]) { return '{' + $Value.ToString() + '}' }
    if ($Value -is [System.Collections.IDictionary]) {
        $pairs = @($Value.Keys | ForEach-Object { "$_=" + (Format-ShouldValue $Value[$_]) })
        return '@{' + ($pairs -join '; ') + '}'
    }
    if ($Value -is [System.Collections.IList]) {
        $items = @($Value | ForEach-Object { Format-ShouldValue $_ })
        return '@(' + ($items -join ', ') + ')'
    }
    return [string] $Value
}

function Test-ValuesEqual {
    param($Actual, $Expected, [bool] $CaseSensitive)
    if ($null -eq $Actual -or $null -eq $Expected) {
        return ($null -eq $Actual -and $null -eq $Expected)
    }
    $actualList = $Actual -is [System.Collections.IList]
    $expectedList = $Expected -is [System.Collections.IList]
    if ($actualList -or $expectedList) {
        if (-not ($actualList -and $expectedList)) { return $false }
        if ($Actual.Count -ne $Expected.Count) { return $false }
        for ($index = 0; $index -lt $Actual.Count; $index++) {
            if (-not (Test-ValuesEqual $Actual[$index] $Expected[$index] $CaseSensitive)) { return $false }
        }
        return $true
    }
    if ($CaseSensitive) { return [bool] ($Actual -ceq $Expected) }
    return [bool] ($Actual -eq $Expected)
}

function Test-NullOrEmpty {
    param($Value)
    if ($null -eq $Value) { return $true }
    if ($Value -is [string]) { return $Value.Length -eq 0 }
    if ($Value -is [System.Collections.ICollection]) { return $Value.Count -eq 0 }
    return $false
}

function New-ShouldResult {
    param([bool] $Pass, [string] $Message, [string] $NotMessage)
    return @{ Pass = $Pass; Message = $Message; NotMessage = $NotMessage }
}

function Test-ThrowAssertion {
    param($Block, $Expected, [string] $ErrorId, $ExceptionType)
    if ($Block -isnot [scriptblock]) {
        throw 'Should -Throw needs a script block as the actual value.'
    }
    $thrown = $null
    try {
        $null = & $Block
    } catch {
        $thrown = $_
    }
    if ($null -eq $thrown) {
        return New-ShouldResult $false 'Expected an exception, but no exception was thrown.' 'Expected no exception to be thrown.'
    }
    $text = [string] $thrown.Exception.Message
    $problems = [System.Collections.ArrayList]::new()
    if ($Expected) {
        $wanted = [string] $Expected
        $matchesText = ($text -like "*$wanted*") -or ($text.IndexOf($wanted, [System.StringComparison]::OrdinalIgnoreCase) -ge 0)
        if (-not $matchesText) {
            [void] $problems.Add("the message was '$text', not like '$wanted'")
        }
    }
    if ($ErrorId) {
        $actualId = [string] $thrown.FullyQualifiedErrorId
        if ($actualId -notlike "*$ErrorId*") {
            [void] $problems.Add("the error id was '$actualId', not like '$ErrorId'")
        }
    }
    if ($ExceptionType) {
        $type = $ExceptionType -as [type]
        if ($null -eq $type -or $thrown.Exception -isnot $type) {
            [void] $problems.Add("the exception type was '$($thrown.Exception.GetType().FullName)', not '$ExceptionType'")
        }
    }
    if ($problems.Count -eq 0) {
        return New-ShouldResult $true '' ("Expected no exception to be thrown, but an exception was thrown: '$text'.")
    }
    return New-ShouldResult $false ('Expected an exception to be thrown with the given conditions, but ' + ($problems -join '; ') + '.') ''
}

function Test-ParameterAssertion {
    param($Actual, [string] $ParameterName, $Type, [bool] $HasType, [bool] $Mandatory, $DefaultValue, [bool] $HasDefault, [bool] $Completer)
    $command = $null
    if ($Actual -is [System.Management.Automation.CommandInfo]) {
        $command = $Actual
    } else {
        $command = Get-Command -Name ([string] $Actual) -ErrorAction SilentlyContinue | Select-Object -First 1
    }
    if ($null -eq $command) {
        throw "Could not find the command $(Format-ShouldValue $Actual)."
    }
    $label = $command.Name
    $parameter = $null
    if ($null -ne $command.Parameters) { $parameter = $command.Parameters[$ParameterName] }
    if ($null -eq $parameter) {
        return New-ShouldResult $false "Expected command $label to have a parameter $ParameterName, but the command does not have that parameter." "Expected command $label to not have a parameter $ParameterName, but the command has it."
    }
    $problems = [System.Collections.ArrayList]::new()
    if ($HasType) {
        $wantedType = $Type
        if ($wantedType -isnot [type]) { $wantedType = $Type -as [type] }
        if ($parameter.ParameterType -ne $wantedType) {
            [void] $problems.Add("the type was [$($parameter.ParameterType)], not [$wantedType]")
        }
    }
    if ($Mandatory) {
        $attribute = @($parameter.Attributes | Where-Object { $_ -is [System.Management.Automation.ParameterAttribute] -and $_.Mandatory })
        if ($attribute.Count -eq 0) { [void] $problems.Add('the parameter is not mandatory') }
    }
    if ($Completer) {
        $attribute = @($parameter.Attributes | Where-Object { $_ -is [System.Management.Automation.ArgumentCompleterAttribute] })
        if ($attribute.Count -eq 0) { [void] $problems.Add('the parameter has no argument completer') }
    }
    if ($HasDefault) {
        $text = $null
        try {
            $ast = $command.ScriptBlock.Ast
            $candidates = @()
            if ($null -ne $ast.Parameters) { $candidates = @($ast.Parameters) }
            if ($candidates.Count -eq 0 -and $null -ne $ast.ParamBlock) { $candidates = @($ast.ParamBlock.Parameters) }
            if ($candidates.Count -eq 0 -and $null -ne $ast.Body -and $null -ne $ast.Body.ParamBlock) { $candidates = @($ast.Body.ParamBlock.Parameters) }
            $found = $candidates | Where-Object { $_.Name.VariablePath.UserPath -eq $ParameterName } | Select-Object -First 1
            if ($null -ne $found -and $null -ne $found.DefaultValue) { $text = $found.DefaultValue.Extent.Text.Trim("'", '"') }
        } catch {
            $text = $null
        }
        if ($text -ne [string] $DefaultValue) {
            [void] $problems.Add("the default value was '$text', not '$DefaultValue'")
        }
    }
    if ($problems.Count -eq 0) {
        return New-ShouldResult $true '' "Expected command $label to not have a parameter $ParameterName with the given properties, but it has them."
    }
    return New-ShouldResult $false ("Expected command $label to have a parameter $ParameterName with the given properties, but " + ($problems -join '; ') + '.') ''
}

function Get-InvocationCount {
    param($Run, [string] $CommandName, $Filter, [string] $ScopeName)
    $key = $CommandName.ToLowerInvariant()
    $base = $Run.Scope
    if ($ScopeName -eq 'Describe' -or $ScopeName -eq 'Context') { $base = $Run.Current }
    $count = 0
    foreach ($call in $Run.Calls) {
        if ($call.Name -ne $key) { continue }
        if ($null -ne $base) {
            $cursor = $call.Scope
            $inside = $false
            while ($null -ne $cursor) {
                if ($cursor.Id -eq $base.Id) { $inside = $true; break }
                $cursor = $cursor.Parent
            }
            if (-not $inside) { continue }
        }
        if ($null -ne $Filter) {
            $saved = Push-GlobalVariable -Variables $call.Bound
            try {
                if (-not [bool] (& $Filter)) { continue }
            } finally {
                Pop-GlobalVariable -Saved $saved
            }
        }
        $count++
    }
    return $count
}

function Test-InvokeAssertion {
    param([string] $CommandName, [int] $Times, [bool] $Exactly, [bool] $Negate, $Filter, [string] $Scope)
    $run = Get-PesterRun
    $count = Get-InvocationCount -Run $run -CommandName $CommandName -Filter $Filter -ScopeName $Scope
    if ($Negate) {
        if ($count -eq 0) { return New-ShouldResult $true '' '' }
        return New-ShouldResult $false "Expected $CommandName to not be called, but it was called $count times." ''
    }
    if ($Exactly) {
        if ($count -eq $Times) { return New-ShouldResult $true '' '' }
        return New-ShouldResult $false "Expected $CommandName to be called $Times times exactly, but it was called $count times." ''
    }
    if ($count -ge $Times) { return New-ShouldResult $true '' '' }
    return New-ShouldResult $false "Expected $CommandName to be called at least $Times times, but it was called $count times." ''
}

function Should {
    [CmdletBinding()]
    param(
        [Parameter(ValueFromPipeline = $true)] [object] $ActualValue,
        [Parameter(Position = 0)] [object] $ExpectedValue,
        [switch] $Not,
        [switch] $Be,
        [switch] $BeExactly,
        [switch] $BeNullOrEmpty,
        [switch] $BeTrue,
        [switch] $BeFalse,
        [switch] $BeOfType,
        [switch] $BeGreaterThan,
        [switch] $BeLessThan,
        [switch] $BeGreaterOrEqual,
        [switch] $BeLessOrEqual,
        [switch] $Match,
        [switch] $MatchExactly,
        [switch] $Like,
        [switch] $BeLike,
        [switch] $Contain,
        [switch] $HaveCount,
        [switch] $Throw,
        [switch] $Exist,
        [switch] $FileContentMatch,
        [switch] $BeIn,
        [switch] $HaveParameter,
        [switch] $Invoke,
        [string] $Because,
        [string] $ExpectedMessage,
        [string] $ErrorId,
        [string] $ExceptionType,
        [string] $CommandName,
        [int] $Times = 1,
        [switch] $Exactly,
        [scriptblock] $ParameterFilter,
        [string] $ModuleName,
        [string] $Scope,
        [object] $Type,
        [switch] $Mandatory,
        [object] $DefaultValue,
        [switch] $HasArgumentCompleter
    )
    begin {
        $items = [System.Collections.ArrayList]::new()
    }
    process {
        [void] $items.Add($ActualValue)
    }
    end {
        $operators = @(
            'BeExactly', 'BeNullOrEmpty', 'BeTrue', 'BeFalse', 'BeOfType', 'BeGreaterThan', 'BeLessThan',
            'BeGreaterOrEqual', 'BeLessOrEqual', 'MatchExactly', 'Match', 'BeLike', 'Like', 'Contain',
            'HaveCount', 'Throw', 'Exist', 'FileContentMatch', 'BeIn', 'HaveParameter', 'Invoke', 'Be'
        )
        $selected = $null
        foreach ($operator in $operators) {
            if ($PSBoundParameters.ContainsKey($operator)) { $selected = $operator; break }
        }
        if ($null -eq $selected) {
            throw 'Should needs an assertion operator, for example -Be or -BeNullOrEmpty.'
        }

        $actual = $null
        if ($items.Count -eq 1) {
            $actual = $items[0]
        } elseif ($items.Count -gt 1) {
            $actual = @($items)
        }
        $collection = @()
        if ($items.Count -eq 1) {
            if ($null -ne $items[0]) { $collection = @($items[0]) }
        } elseif ($items.Count -gt 1) {
            $collection = @($items)
        }
        $expected = $ExpectedValue
        $shown = Format-ShouldValue $actual
        $wanted = Format-ShouldValue $expected
        $result = $null
        $flip = $true

        switch ($selected) {
            'Be' {
                $pass = Test-ValuesEqual $actual $expected $false
                $result = New-ShouldResult $pass "Expected $wanted, but got $shown." "Expected $wanted to be different from the actual value, but got the same value."
            }
            'BeExactly' {
                $pass = Test-ValuesEqual $actual $expected $true
                $result = New-ShouldResult $pass "Expected exactly $wanted, but got $shown." "Expected exactly $wanted to be different from the actual value, but got the same value."
            }
            'BeNullOrEmpty' {
                $pass = (Test-NullOrEmpty $actual) -or ($items.Count -eq 0)
                $result = New-ShouldResult $pass "Expected `$null or empty, but got $shown." 'Expected a value, but got $null or empty.'
            }
            'BeTrue' {
                $pass = [bool] $actual
                $result = New-ShouldResult $pass "Expected `$true or a truthy value, but got $shown." "Expected `$false or a falsy value, but got $shown."
            }
            'BeFalse' {
                $pass = -not [bool] $actual
                $result = New-ShouldResult $pass "Expected `$false or a falsy value, but got $shown." "Expected `$true or a truthy value, but got $shown."
            }
            'BeOfType' {
                $target = $expected
                if ($target -isnot [type]) { $target = [string] $expected -as [type] }
                if ($null -eq $target) { throw "Could not find the type $wanted." }
                $pass = $null -ne $actual -and $actual -is $target
                $typeName = 'no type'
                if ($null -ne $actual) { $typeName = '[' + $actual.GetType().FullName + ']' }
                $result = New-ShouldResult $pass "Expected a value of type [$($target.FullName)], but got $shown of $typeName." "Expected a value that is not of type [$($target.FullName)], but got $shown of $typeName."
            }
            'BeGreaterThan' {
                $pass = [bool] ($actual -gt $expected)
                $result = New-ShouldResult $pass "Expected the actual value to be greater than $wanted, but got $shown." "Expected the actual value to be less than or equal to $wanted, but got $shown."
            }
            'BeLessThan' {
                $pass = [bool] ($actual -lt $expected)
                $result = New-ShouldResult $pass "Expected the actual value to be less than $wanted, but got $shown." "Expected the actual value to be greater than or equal to $wanted, but got $shown."
            }
            'BeGreaterOrEqual' {
                $pass = [bool] ($actual -ge $expected)
                $result = New-ShouldResult $pass "Expected the actual value to be greater than or equal to $wanted, but got $shown." "Expected the actual value to be less than $wanted, but got $shown."
            }
            'BeLessOrEqual' {
                $pass = [bool] ($actual -le $expected)
                $result = New-ShouldResult $pass "Expected the actual value to be less than or equal to $wanted, but got $shown." "Expected the actual value to be greater than $wanted, but got $shown."
            }
            'Match' {
                $pass = [bool] ([string] $actual -match [string] $expected)
                $result = New-ShouldResult $pass "Expected regular expression $wanted to match $shown, but it did not match." "Expected regular expression $wanted to not match $shown, but it did match."
            }
            'MatchExactly' {
                $pass = [bool] ([string] $actual -cmatch [string] $expected)
                $result = New-ShouldResult $pass "Expected regular expression $wanted to match $shown case-sensitively, but it did not match." "Expected regular expression $wanted to not match $shown case-sensitively, but it did match."
            }
            { $_ -eq 'Like' -or $_ -eq 'BeLike' } {
                $pass = [bool] ([string] $actual -like [string] $expected)
                $result = New-ShouldResult $pass "Expected $shown to be like the wildcard $wanted, but it did not match." "Expected $shown to not be like the wildcard $wanted, but it did match."
            }
            'Contain' {
                $pass = $false
                foreach ($candidate in $collection) {
                    if (Test-ValuesEqual $candidate $expected $false) { $pass = $true; break }
                }
                $result = New-ShouldResult $pass "Expected $wanted to be found in collection $shown, but it was not found." "Expected $wanted to not be found in collection $shown, but it was found."
            }
            'BeIn' {
                $pass = $false
                foreach ($candidate in @($expected)) {
                    if (Test-ValuesEqual $actual $candidate $false) { $pass = $true; break }
                }
                $result = New-ShouldResult $pass "Expected $shown to be found in collection $wanted, but it was not found." "Expected $shown to not be found in collection $wanted, but it was found."
            }
            'HaveCount' {
                $size = $collection.Count
                $pass = $size -eq [int] $expected
                $result = New-ShouldResult $pass "Expected a collection with size $wanted, but got a collection with size $size $shown." "Expected a collection with a size different from $wanted, but it has that size."
            }
            'Throw' {
                $wantedMessage = $ExpectedMessage
                if (-not $wantedMessage -and $null -ne $expected) { $wantedMessage = [string] $expected }
                $result = Test-ThrowAssertion -Block $actual -Expected $wantedMessage -ErrorId $ErrorId -ExceptionType $ExceptionType
            }
            'Exist' {
                $pass = $null -ne $actual -and (Test-Path -LiteralPath ([string] $actual))
                $result = New-ShouldResult $pass "Expected path $shown to exist, but it did not exist." "Expected path $shown to not exist, but it did exist."
            }
            'FileContentMatch' {
                $pass = $false
                if ($null -ne $actual -and (Test-Path -LiteralPath ([string] $actual) -PathType Leaf)) {
                    foreach ($line in @(Get-Content -LiteralPath ([string] $actual))) {
                        if ([string] $line -match [string] $expected) { $pass = $true; break }
                    }
                }
                $result = New-ShouldResult $pass "Expected file $shown to contain a match for $wanted, but it did not." "Expected file $shown to not contain a match for $wanted, but it did."
            }
            'HaveParameter' {
                $name = [string] $expected
                $result = Test-ParameterAssertion -Actual $actual -ParameterName $name -Type $Type -HasType $PSBoundParameters.ContainsKey('Type') -Mandatory ([bool] $Mandatory) -DefaultValue $DefaultValue -HasDefault $PSBoundParameters.ContainsKey('DefaultValue') -Completer ([bool] $HasArgumentCompleter)
            }
            'Invoke' {
                $target = $CommandName
                if (-not $target) { $target = [string] $expected }
                $flip = $false
                $result = Test-InvokeAssertion -CommandName $target -Times $Times -Exactly ([bool] $Exactly) -Negate ([bool] $Not) -Filter $ParameterFilter -Scope $Scope
            }
        }

        $passed = [bool] $result.Pass
        if ($flip -and $Not) { $passed = -not $passed }
        if ($passed) { return }
        $message = $result.Message
        if ($flip -and $Not) { $message = $result.NotMessage }
        if ($Because) {
            $message = $message.TrimEnd('.') + ", because $Because."
        }
        throw $message
    }
}

# ---------------------------------------------------------------------------
# Mock
# ---------------------------------------------------------------------------

function New-MockDefinition {
    param([string] $Name, $Command, [string] $ScopeName)
    $parts = [System.Collections.ArrayList]::new()
    if ($null -ne $Command -and $null -ne $Command.Parameters) {
        foreach ($parameterName in $Command.Parameters.Keys) {
            if ($script:CommonParameters -contains $parameterName) { continue }
            if ($Command.Parameters[$parameterName].SwitchParameter) {
                [void] $parts.Add("[switch] `$$parameterName")
            } else {
                [void] $parts.Add("`$$parameterName")
            }
        }
    }
    [void] $parts.Add('[Parameter(ValueFromRemainingArguments = $true)] $PesterRemainingArguments')
    $parameterText = $parts -join ",`n        "
    return @"
function ${ScopeName}:$Name {
    [CmdletBinding()]
    param(
        $parameterText
    )
    `$PesterInput = @(`$input)
    Invoke-PesterMockDispatch -MockName '$Name' -BoundParameters `$PSBoundParameters -RemainingArguments `$PesterRemainingArguments -PipelineInput `$PesterInput
}
"@
}

function Find-MockModule {
    param([string] $ModuleName)
    $module = Get-Module -Name $ModuleName | Select-Object -First 1
    if ($null -eq $module) {
        throw "No module named '$ModuleName' is currently loaded."
    }
    return $module
}

function Mock {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory, Position = 0)] [string] $CommandName,
        [Parameter(Position = 1)] [scriptblock] $MockWith = {},
        [switch] $Verifiable,
        [scriptblock] $ParameterFilter,
        [string] $ModuleName
    )
    $run = Get-PesterRun
    $scope = $run.Scope
    if ($null -eq $scope) { $scope = Get-RootScope -Run $run }
    $key = $CommandName.ToLowerInvariant()
    $module = $null
    if ($ModuleName) { $module = Find-MockModule -ModuleName $ModuleName }
    $mockKey = $key
    if ($ModuleName) { $mockKey = $ModuleName.ToLowerInvariant() + '\' + $key }

    $records = $script:Mocks[$mockKey]
    $original = $null
    $saved = $null
    if ($null -eq $records -or $records.Count -eq 0) {
        if ($null -ne $module) {
            $original = & $module { param($n) Get-Command -Name $n -ErrorAction SilentlyContinue | Select-Object -First 1 } $CommandName
        } else {
            $original = Get-Command -Name $CommandName -ErrorAction SilentlyContinue | Select-Object -First 1
            $existingFunction = Get-Item -Path "Function:\$CommandName" -ErrorAction SilentlyContinue
            if ($null -ne $existingFunction) { $saved = $existingFunction.ScriptBlock }
        }
        if ($null -eq $original) {
            throw "Could not find the command $CommandName."
        }
        if ($null -ne $module) {
            $definition = New-MockDefinition -Name $CommandName -Command $original -ScopeName 'script'
            & $module { param($text) Invoke-Expression $text } $definition
        } else {
            $definition = New-MockDefinition -Name $CommandName -Command $original -ScopeName 'global'
            Invoke-Expression $definition
        }
        $records = [System.Collections.ArrayList]::new()
        $script:Mocks[$mockKey] = $records
    } else {
        $original = $records[0].Original
        $saved = $records[0].SavedFunction
    }
    $record = @{
        Name = $CommandName
        Key = $key
        MockKey = $mockKey
        MockWith = $MockWith
        ParameterFilter = $ParameterFilter
        Original = $original
        SavedFunction = $saved
        Module = $module
        Scope = $scope
        Verifiable = [bool] $Verifiable
    }
    [void] $records.Add($record)
    [void] $scope.Mocks.Add($record)
}

function Remove-ScopeMock {
    param($Scope)
    foreach ($record in @($Scope.Mocks)) {
        $records = $script:Mocks[$record.MockKey]
        if ($null -eq $records) { continue }
        $records.Remove($record)
        if ($records.Count -gt 0) { continue }
        $script:Mocks.Remove($record.MockKey)
        if ($null -ne $record.Module) {
            & $record.Module { param($n) Remove-Item -Path "Function:\$n" -ErrorAction SilentlyContinue } $record.Name
            continue
        }
        Remove-Item -Path "Function:\$($record.Name)" -ErrorAction SilentlyContinue
        if ($null -ne $record.SavedFunction) {
            Set-Item -Path "Function:\$($record.Name)" -Value $record.SavedFunction
        }
    }
    $Scope.Mocks.Clear()
}

function Invoke-PesterMockDispatch {
    [CmdletBinding()]
    param(
        [string] $MockName,
        [System.Collections.IDictionary] $BoundParameters,
        [object[]] $RemainingArguments,
        [object[]] $PipelineInput
    )
    $run = Get-PesterRun
    $key = $MockName.ToLowerInvariant()
    $records = $null
    foreach ($candidate in @($script:Mocks.Keys)) {
        if ($candidate -eq $key -or $candidate.EndsWith('\' + $key)) {
            $records = $script:Mocks[$candidate]
            break
        }
    }
    $variables = @{}
    foreach ($name in $BoundParameters.Keys) {
        if ($name -ne 'PesterRemainingArguments') { $variables[[string] $name] = $BoundParameters[$name] }
    }
    $saved = Push-GlobalVariable -Variables $variables
    try {
        $selected = $null
        if ($null -ne $records) {
            for ($index = $records.Count - 1; $index -ge 0; $index--) {
                $record = $records[$index]
                if ($null -ne $record.ParameterFilter -and [bool] (& $record.ParameterFilter)) {
                    $selected = $record
                    break
                }
            }
            if ($null -eq $selected) {
                for ($index = $records.Count - 1; $index -ge 0; $index--) {
                    if ($null -eq $records[$index].ParameterFilter) { $selected = $records[$index]; break }
                }
            }
        }
        [void] $run.Calls.Add(@{ Name = $key; Bound = $variables; Scope = $run.Scope })
        $extra = @($RemainingArguments | Where-Object { $null -ne $_ })
        if ($null -ne $selected) {
            if (@($PipelineInput).Count -gt 0) {
                $PipelineInput | & $selected.MockWith @extra
            } else {
                & $selected.MockWith @extra
            }
        } elseif ($null -ne $records -and $records.Count -gt 0) {
            $first = $records[0]
            if ($null -ne $first.SavedFunction) {
                & $first.SavedFunction @variables @extra
            } elseif ($first.Original.CommandType -eq 'Cmdlet' -and $first.Original.ModuleName) {
                & ($first.Original.ModuleName + '\' + $first.Original.Name) @variables @extra
            } else {
                & $first.Original @variables @extra
            }
        }
    } finally {
        Pop-GlobalVariable -Saved $saved
    }
}

function InModuleScope {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory, Position = 0)] [string] $ModuleName,
        [Parameter(Mandatory, Position = 1)] [scriptblock] $ScriptBlock,
        [System.Collections.IDictionary] $Parameters,
        [object[]] $ArgumentList
    )
    $module = Get-Module -Name $ModuleName | Select-Object -First 1
    if ($null -eq $module) {
        throw "No module named '$ModuleName' is currently loaded."
    }
    $saved = $null
    if ($null -ne $Parameters) { $saved = Push-GlobalVariable -Variables $Parameters }
    try {
        if ($ArgumentList) {
            & $module $ScriptBlock @ArgumentList
        } else {
            & $module $ScriptBlock
        }
    } finally {
        Pop-GlobalVariable -Saved $saved
    }
}

# ---------------------------------------------------------------------------
# Invoke-Pester
# ---------------------------------------------------------------------------

function Find-TestFile {
    param([string[]] $Path)
    foreach ($entry in $Path) {
        if (-not (Test-Path -Path $entry)) {
            throw "Path '$entry' was not found."
        }
        if (Test-Path -Path $entry -PathType Leaf) {
            Get-Item -Path $entry
        } else {
            Get-ChildItem -Path $entry -Recurse -File -Filter '*.Tests.ps1' | Sort-Object -Property FullName
        }
    }
}

function Invoke-Pester {
    [CmdletBinding()]
    param(
        [Parameter(Position = 0)] [string[]] $Path = @('.'),
        [ValidateSet('None', 'Minimal', 'Normal', 'Detailed', 'Diagnostic')] [string] $Output = 'Normal',
        [switch] $PassThru,
        [string[]] $Tag,
        [string[]] $ExcludeTag
    )
    $previous = $script:Run
    $run = New-PesterRun -Tag $Tag -ExcludeTag $ExcludeTag -Output $Output
    $script:Run = $run
    $watch = [System.Diagnostics.Stopwatch]::StartNew()
    try {
        foreach ($file in @(Find-TestFile -Path $Path)) {
            $run.Current = $null
            $run.Scope = $null
            Write-PesterLine $run 2 "Running tests from '$($file.FullName)'" 'Cyan'
            try {
                $null = & $file.FullName
            } catch {
                $entry = Add-TestResult -Run $run -Name $file.Name -Path $file.Name -Result 'Failed' -Duration 0 -ErrorMessage $_.Exception.Message -Reason '' -Tag @() -Kind 'Container'
                Write-TestResult -Run $run -Entry $entry -Depth 0
            }
        }
    } finally {
        $watch.Stop()
        $script:Run = $previous
    }
    $passed = @($run.Results | Where-Object { $_.Result -eq 'Passed' }).Count
    $failed = @($run.Results | Where-Object { $_.Result -eq 'Failed' }).Count
    $skipped = @($run.Results | Where-Object { $_.Result -eq 'Skipped' }).Count
    $notRun = @($run.Results | Where-Object { $_.Result -eq 'NotRun' }).Count
    $total = $passed + $failed + $skipped + $notRun
    $summary = "Tests Passed: $passed, Failed: $failed, Skipped: $skipped, Inconclusive: 0, NotRun: $notRun"
    $color = 'Green'
    if ($failed -gt 0) { $color = 'Red' }
    Write-PesterLine $run 1 $summary $color
    if ($PassThru) {
        $result = [pscustomobject] @{
            Result = $(if ($failed -gt 0) { 'Failed' } else { 'Passed' })
            TotalCount = $total
            PassedCount = $passed
            FailedCount = $failed
            SkippedCount = $skipped
            InconclusiveCount = 0
            NotRunCount = $notRun
            Tests = @($run.Results | Where-Object { $_.Kind -eq 'Test' })
            Failed = @($run.Results | Where-Object { $_.Result -eq 'Failed' })
            Duration = $watch.Elapsed
        }
        $result.PSObject.TypeNames.Insert(0, 'Pester.Run')
        return $result
    }
}

Export-ModuleMember -Function @(
    'Describe', 'Context', 'It', 'BeforeAll', 'AfterAll', 'BeforeEach', 'AfterEach',
    'BeforeDiscovery', 'Should', 'Mock', 'InModuleScope', 'Set-ItResult', 'Invoke-Pester',
    'Invoke-PesterMockDispatch'
)
