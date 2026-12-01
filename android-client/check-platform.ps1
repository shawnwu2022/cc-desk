param(
    [Parameter(Mandatory=$true)][string]$Sdk,
    [Parameter(Mandatory=$true)][string]$Jdk,
    [Parameter(Mandatory=$true)][string]$ZxingCore,
    [string]$OutputRoot
)
$ErrorActionPreference = 'Stop'
$ZxingCore = (Resolve-Path -LiteralPath $ZxingCore).Path
if ((Get-FileHash -LiteralPath $ZxingCore -Algorithm SHA256).Hash -ne '8D8064C1636FDAEF7189DD9055C7D59950A8940A12F2293956446EC3C109FD82') {
    throw 'Expected the pinned ZXing Core 3.5.3 Maven artifact'
}
$root = $PSScriptRoot
if ([string]::IsNullOrWhiteSpace($OutputRoot)) {
    $OutputRoot = Join-Path $root 'out'
} else {
    $directory = Get-Item -LiteralPath $OutputRoot
    if (-not $directory.PSIsContainer -or $directory.PSProvider.Name -ne 'FileSystem' -or
        ($directory.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw 'OutputRoot must be an existing physical directory'
    }
    $OutputRoot = $directory.FullName
}
$out = Join-Path $OutputRoot ([guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force "$out/platform", "$out/unit" | Out-Null
$platform = Join-Path $Sdk 'platforms/android-35/android.jar'
$signature = "$root/src/cn/ccdesk/android/P256Signature.java"
$platformSources = @(Get-ChildItem "$root/src" -Recurse -Filter "*.java" -File | Select-Object -ExpandProperty FullName)
& "$Jdk/bin/javac.exe" -encoding UTF-8 --release 8 -Xlint:-options -classpath "$platform;$ZxingCore" -d "$out/platform" @platformSources
if ($LASTEXITCODE -ne 0) { throw 'Android API compile failed' }
& "$Jdk/bin/javac.exe" -encoding UTF-8 -d "$out/unit" $signature "$root/tests/cn/ccdesk/android/P256SignatureTest.java"
if ($LASTEXITCODE -ne 0) { throw 'JVM test compile failed' }
& "$Jdk/bin/java.exe" -cp "$out/unit" cn.ccdesk.android.P256SignatureTest
if ($LASTEXITCODE -ne 0) { throw 'JVM test failed' }
& "$Jdk/bin/javac.exe" -encoding UTF-8 -classpath "$out/platform;$platform" -d "$out/unit" "$root/tests/cn/ccdesk/android/DesktopAliasTest.java"
if ($LASTEXITCODE -ne 0) { throw 'Desktop alias JVM test compile failed' }
& "$Jdk/bin/java.exe" -cp "$out/unit;$out/platform;$platform" cn.ccdesk.android.DesktopAliasTest
if ($LASTEXITCODE -ne 0) { throw 'Desktop alias JVM test failed' }
& "$Jdk/bin/javac.exe" -encoding UTF-8 -classpath "$out/platform;$platform" -d "$out/unit" "$root/tests/cn/ccdesk/android/PairingRecoveryLinkTest.java"
if ($LASTEXITCODE -ne 0) { throw 'Pairing recovery JVM test compile failed' }
& "$Jdk/bin/java.exe" -cp "$out/unit;$out/platform;$platform" cn.ccdesk.android.PairingRecoveryLinkTest
if ($LASTEXITCODE -ne 0) { throw 'Pairing recovery JVM test failed' }
& "$Jdk/bin/javac.exe" -encoding UTF-8 -d "$out/unit" "$root/src/cn/ccdesk/android/TerminalKeyShelfState.java" "$root/tests/cn/ccdesk/android/TerminalKeyShelfStateTest.java"
if ($LASTEXITCODE -ne 0) { throw 'Terminal key shelf JVM test compile failed' }
& "$Jdk/bin/java.exe" -cp "$out/unit" cn.ccdesk.android.TerminalKeyShelfStateTest
if ($LASTEXITCODE -ne 0) { throw 'Terminal key shelf JVM test failed' }

& "$Jdk/bin/javac.exe" -encoding UTF-8 -d "$out/unit" "$root/src/cn/ccdesk/android/TerminalViewportState.java" "$root/tests/cn/ccdesk/android/TerminalViewportStateTest.java"
if ($LASTEXITCODE -ne 0) { throw 'Terminal viewport JVM test compile failed' }
& "$Jdk/bin/java.exe" -cp "$out/unit" cn.ccdesk.android.TerminalViewportStateTest
if ($LASTEXITCODE -ne 0) { throw 'Terminal viewport JVM test failed' }

& "$Jdk/bin/javac.exe" -encoding UTF-8 -d "$out/unit" "$root/src/cn/ccdesk/android/TerminalDraft.java" "$root/tests/cn/ccdesk/android/TerminalDraftTest.java"
if ($LASTEXITCODE -ne 0) { throw 'Terminal draft JVM test compile failed' }
& "$Jdk/bin/java.exe" -cp "$out/unit" cn.ccdesk.android.TerminalDraftTest
if ($LASTEXITCODE -ne 0) { throw 'Terminal draft JVM test failed' }

& "$Jdk/bin/javac.exe" -encoding UTF-8 -d "$out/unit" "$root/src/cn/ccdesk/android/SessionTitleFilter.java" "$root/tests/cn/ccdesk/android/SessionTitleFilterTest.java"
if ($LASTEXITCODE -ne 0) { throw 'Session title filter JVM test compile failed' }
& "$Jdk/bin/java.exe" -cp "$out/unit" cn.ccdesk.android.SessionTitleFilterTest
if ($LASTEXITCODE -ne 0) { throw 'Session title filter JVM test failed' }

& "$Jdk/bin/javac.exe" -encoding UTF-8 -d "$out/unit" "$root/src/cn/ccdesk/android/SessionSearchCoverage.java" "$root/tests/cn/ccdesk/android/SessionSearchCoverageTest.java"
if ($LASTEXITCODE -ne 0) { throw 'Session search coverage JVM test compile failed' }
& "$Jdk/bin/java.exe" -cp "$out/unit" cn.ccdesk.android.SessionSearchCoverageTest
if ($LASTEXITCODE -ne 0) { throw 'Session search coverage JVM test failed' }

& "$Jdk/bin/javac.exe" -encoding UTF-8 -d "$out/unit" "$root/src/cn/ccdesk/android/SessionDisplayTitle.java" "$root/tests/cn/ccdesk/android/SessionDisplayTitleTest.java"
if ($LASTEXITCODE -ne 0) { throw 'Session display title JVM test compile failed' }
& "$Jdk/bin/java.exe" -cp "$out/unit" cn.ccdesk.android.SessionDisplayTitleTest
if ($LASTEXITCODE -ne 0) { throw 'Session display title JVM test failed' }

& "$Jdk/bin/javac.exe" -encoding UTF-8 -classpath "$out/platform" -d "$out/unit" "$root/tests/cn/ccdesk/android/ScanPreviewGeometryTest.java"
if ($LASTEXITCODE -ne 0) { throw 'Scan preview geometry test compilation failed' }
& "$Jdk/bin/java.exe" -cp "$out/unit;$out/platform" cn.ccdesk.android.ScanPreviewGeometryTest
if ($LASTEXITCODE -ne 0) { throw 'Scan preview geometry test failed' }

& "$Jdk/bin/javac.exe" -encoding UTF-8 -d "$out/unit" "$root/src/cn/ccdesk/android/WholeDesktopTarget.java" "$root/tests/cn/ccdesk/android/WholeDesktopTargetTest.java"
if ($LASTEXITCODE -ne 0) { throw 'Whole desktop target JVM test compilation failed' }
& "$Jdk/bin/java.exe" -cp "$out/unit" cn.ccdesk.android.WholeDesktopTargetTest
if ($LASTEXITCODE -ne 0) { throw 'Whole desktop target JVM test failed' }

& "$Jdk/bin/javac.exe" -encoding UTF-8 -d "$out/unit" "$root/src/cn/ccdesk/android/MobileAppearance.java" "$root/tests/cn/ccdesk/android/MobileAppearanceTest.java"
if ($LASTEXITCODE -ne 0) { throw 'Mobile appearance JVM test compile failed' }
& "$Jdk/bin/java.exe" -classpath "$out/unit" cn.ccdesk.android.MobileAppearanceTest
if ($LASTEXITCODE -ne 0) { throw 'Mobile appearance JVM test failed' }

& "$Jdk/bin/javac.exe" -encoding UTF-8 -d "$out/unit" "$root/src/cn/ccdesk/android/WorkbenchFilter.java" "$root/src/cn/ccdesk/android/MobileSessionActions.java" "$root/tests/cn/ccdesk/android/WorkbenchFilterTest.java" "$root/tests/cn/ccdesk/android/MobileSessionActionsTest.java"
if ($LASTEXITCODE -ne 0) { throw 'Mobile workbench JVM test compilation failed' }
& "$Jdk/bin/java.exe" -classpath "$out/unit" cn.ccdesk.android.WorkbenchFilterTest
if ($LASTEXITCODE -ne 0) { throw 'Workbench filter JVM test failed' }
& "$Jdk/bin/java.exe" -classpath "$out/unit" cn.ccdesk.android.MobileSessionActionsTest
if ($LASTEXITCODE -ne 0) { throw 'Session actions JVM test failed' }

& "$Jdk/bin/javac.exe" -encoding UTF-8 -d "$out/unit" "$root/src/cn/ccdesk/android/MobileManagementReceipt.java" "$root/tests/cn/ccdesk/android/MobileManagementReceiptTest.java"
if ($LASTEXITCODE -ne 0) { throw 'Mobile management receipt JVM test compile failed' }
& "$Jdk/bin/java.exe" -classpath "$out/unit" cn.ccdesk.android.MobileManagementReceiptTest
if ($LASTEXITCODE -ne 0) { throw 'Mobile management receipt JVM test failed' }


& "$Jdk/bin/javac.exe" -encoding UTF-8 -d "$out/unit" "$root/src/cn/ccdesk/android/SharedCatalogueProgress.java" "$root/tests/cn/ccdesk/android/SharedCatalogueProgressTest.java"
if ($LASTEXITCODE -ne 0) { throw 'Shared catalogue status JVM test compile failed' }
& "$Jdk/bin/java.exe" -classpath "$out/unit" cn.ccdesk.android.SharedCatalogueProgressTest
if ($LASTEXITCODE -ne 0) { throw 'Shared catalogue status JVM test failed' }

& "$Jdk/bin/javac.exe" -encoding UTF-8 -d "$out/unit" "$root/src/cn/ccdesk/android/ForegroundCatalogueRefresh.java" "$root/tests/cn/ccdesk/android/ForegroundCatalogueRefreshTest.java"
if ($LASTEXITCODE -ne 0) { throw 'Foreground catalogue JVM test compile failed' }
& "$Jdk/bin/java.exe" -classpath "$out/unit" cn.ccdesk.android.ForegroundCatalogueRefreshTest
if ($LASTEXITCODE -ne 0) { throw 'Foreground catalogue JVM test failed' }

& "$Jdk/bin/javac.exe" -encoding UTF-8 -d "$out/unit" "$root/src/cn/ccdesk/android/PairingDispatch.java" "$root/tests/cn/ccdesk/android/PairingDispatchTest.java"
if ($LASTEXITCODE -ne 0) { throw 'Pairing dispatch test compilation failed' }
& "$Jdk/bin/java.exe" -cp "$out/unit" cn.ccdesk.android.PairingDispatchTest
if ($LASTEXITCODE -ne 0) { throw 'Pairing dispatch test failed' }

& "$Jdk/bin/javac.exe" -encoding UTF-8 -d "$out/unit" "$root/src/cn/ccdesk/android/TerminalViewMode.java" "$root/tests/cn/ccdesk/android/TerminalViewModeTest.java"
if ($LASTEXITCODE -ne 0) { throw 'Terminal view mode JVM test compile failed' }
& "$Jdk/bin/java.exe" -classpath "$out/unit" cn.ccdesk.android.TerminalViewModeTest
if ($LASTEXITCODE -ne 0) { throw 'Terminal view mode JVM test failed' }
& "$Jdk/bin/javac.exe" -encoding UTF-8 -d "$out/unit" "$root/src/cn/ccdesk/android/WorkbenchPullGesture.java" "$root/tests/cn/ccdesk/android/WorkbenchPullGestureTest.java"
if ($LASTEXITCODE -ne 0) { throw 'Workbench pull gesture JVM test compile failed' }
& "$Jdk/bin/java.exe" -classpath "$out/unit" cn.ccdesk.android.WorkbenchPullGestureTest
if ($LASTEXITCODE -ne 0) { throw 'Workbench pull gesture JVM test failed' }
& "$Jdk/bin/javac.exe" -encoding UTF-8 -classpath "$out/unit" -d "$out/unit" "$root/src/cn/ccdesk/android/WorkbenchFlatCatalogue.java" "$root/tests/cn/ccdesk/android/WorkbenchFlatCatalogueTest.java"
if ($LASTEXITCODE -ne 0) { throw 'Workbench flat catalogue JVM test compile failed' }
& "$Jdk/bin/java.exe" -classpath "$out/unit" cn.ccdesk.android.WorkbenchFlatCatalogueTest
if ($LASTEXITCODE -ne 0) { throw 'Workbench flat catalogue JVM test failed' }
Write-Output 'Android API 35 and JVM checks passed'
