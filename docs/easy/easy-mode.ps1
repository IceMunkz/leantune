# Leantune Easy mode: https://icemunkz.github.io/leantune/easy.html
#
# The only thing the Easy mode AI prompt may run. It can make the changes in
# the list below and no others. The list is Leantune's own recommended set,
# limited to tweaks rated Safe (see crates/catalog/tests/easy_mode.rs).
#
#   -Do Check    look at the PC, change nothing
#   -Do Apply    restore point, backup, undo file on the desktop, then the changes
#   -Do Undo     put everything back from the backup
#   -Do Result   show what the last Apply or Undo did
#   -Skip x,y    with Apply: leave out startup (apps that start with Windows),
#                clean (old temporary files) and/or mouse (mouse acceleration)
#
# Apply and Undo open a new window through Explorer, so Windows runs them and
# not the AI's app. Some desktop apps get a private copy of the registry, and
# changes made from inside them never reach Windows.
[CmdletBinding()]
param(
    [ValidateSet('Check', 'Apply', 'Undo', 'Result')][string]$Do = 'Check',
    [string]$Skip = '',
    [string]$Sid = '',
    [switch]$Launched
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
# PowerShell 7 hands down a module path that breaks Windows PowerShell's own modules.
if ($PSVersionTable.PSVersion.Major -le 5) {
    $env:PSModulePath = "$env:ProgramFiles\WindowsPowerShell\Modules;$PSHOME\Modules"
}

# --- The changes -------------------------------------------------------------
# Written from Leantune's catalog. Don't edit by hand.
# <catalog>
$TweakJson = @'
[
{"actions":[{"kind":"set","name":"MouseSpeed","path":"HKCU\\Control Panel\\Mouse","type":"String","value":"0"},{"kind":"set","name":"MouseThreshold1","path":"HKCU\\Control Panel\\Mouse","type":"String","value":"0"},{"kind":"set","name":"MouseThreshold2","path":"HKCU\\Control Panel\\Mouse","type":"String","value":"0"}],"id":"input.disable_pointer_acceleration","lowend":false,"max":0,"min":0,"name":"Disable mouse acceleration (Enhance pointer precision)","power":false},
{"actions":[{"kind":"set","name":"Flags","path":"HKCU\\Control Panel\\Accessibility\\StickyKeys","type":"String","value":"506"}],"id":"input.disable_sticky_keys_prompt","lowend":false,"max":0,"min":0,"name":"Disable the Sticky Keys shortcut prompt","power":false},
{"actions":[{"kind":"set","name":"HiberbootEnabled","path":"HKLM\\SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Power","type":"DWord","value":0}],"id":"power.disable_fast_startup","lowend":false,"max":0,"min":0,"name":"Disable Fast Startup","power":true},
{"actions":[{"kind":"set","name":"AllowNewsAndInterests","path":"HKLM\\SOFTWARE\\Policies\\Microsoft\\Dsh","type":"DWord","value":0},{"kind":"set","name":"value","path":"HKLM\\SOFTWARE\\Microsoft\\PolicyManager\\default\\NewsAndInterests\\AllowNewsAndInterests","type":"DWord","value":0},{"kind":"set","name":"EnableFeeds","path":"HKLM\\SOFTWARE\\Policies\\Microsoft\\Windows\\Windows Feeds","type":"DWord","value":0}],"id":"debloat.disable_widgets","lowend":false,"max":0,"min":19041,"name":"Disable Widgets (News and interests)","power":false},
{"actions":[{"kind":"set","name":"DODownloadMode","path":"HKLM\\SOFTWARE\\Policies\\Microsoft\\Windows\\DeliveryOptimization","type":"DWord","value":0}],"id":"network.disable_delivery_optimization_p2p","lowend":false,"max":0,"min":10240,"name":"Disable Delivery Optimization peer sharing","power":false},
{"actions":[{"kind":"task","path":"\\Microsoft\\Windows\\Customer Experience Improvement Program\\Consolidator"},{"kind":"task","path":"\\Microsoft\\Windows\\Customer Experience Improvement Program\\UsbCeip"},{"kind":"task","path":"\\Microsoft\\Windows\\Autochk\\Proxy"},{"kind":"task","path":"\\Microsoft\\Windows\\DiskDiagnostic\\Microsoft-Windows-DiskDiagnosticDataCollector"},{"kind":"task","path":"\\Microsoft\\Windows\\Feedback\\Siuf\\DmClient"},{"kind":"task","path":"\\Microsoft\\Windows\\Feedback\\Siuf\\DmClientOnScenarioDownload"},{"kind":"task","path":"\\Microsoft\\Windows\\Windows Error Reporting\\QueueReporting"}],"id":"privacy.disable_telemetry_tasks","lowend":false,"max":0,"min":10240,"name":"Disable telemetry scheduled tasks","power":false},
{"actions":[{"kind":"set","name":"NumberOfSIUFInPeriod","path":"HKCU\\SOFTWARE\\Microsoft\\Siuf\\Rules","type":"DWord","value":0},{"kind":"delete","name":"PeriodInNanoSeconds","path":"HKCU\\SOFTWARE\\Microsoft\\Siuf\\Rules"}],"id":"privacy.disable_feedback_requests","lowend":false,"max":0,"min":10240,"name":"Never ask for feedback","power":false},
{"actions":[{"kind":"set","name":"Disabled","path":"HKLM\\SOFTWARE\\Policies\\Microsoft\\Windows\\Windows Error Reporting","type":"DWord","value":1},{"kind":"set","name":"DoReport","path":"HKLM\\SOFTWARE\\Policies\\Microsoft\\PCHealth\\ErrorReporting","type":"DWord","value":0},{"kind":"set","name":"DontSendAdditionalData","path":"HKCU\\Software\\Microsoft\\Windows\\Windows Error Reporting","type":"DWord","value":1}],"id":"privacy.disable_error_reporting","lowend":false,"max":0,"min":0,"name":"Disable Windows Error Reporting","power":false},
{"actions":[{"kind":"set","name":"EnableActivityFeed","path":"HKLM\\SOFTWARE\\Policies\\Microsoft\\Windows\\System","type":"DWord","value":0},{"kind":"set","name":"PublishUserActivities","path":"HKLM\\SOFTWARE\\Policies\\Microsoft\\Windows\\System","type":"DWord","value":0},{"kind":"set","name":"UploadUserActivities","path":"HKLM\\SOFTWARE\\Policies\\Microsoft\\Windows\\System","type":"DWord","value":0}],"id":"privacy.disable_activity_history","lowend":false,"max":0,"min":10240,"name":"Disable activity history","power":false},
{"actions":[{"kind":"set","name":"DisabledByGroupPolicy","path":"HKLM\\SOFTWARE\\Policies\\Microsoft\\Windows\\AdvertisingInfo","type":"DWord","value":1}],"id":"privacy.disable_advertising_id","lowend":false,"max":0,"min":9600,"name":"Disable the advertising ID","power":false},
{"actions":[{"kind":"set","name":"DisableWindowsConsumerFeatures","path":"HKLM\\SOFTWARE\\Policies\\Microsoft\\Windows\\CloudContent","type":"DWord","value":1},{"kind":"set","name":"DisableSoftLanding","path":"HKLM\\SOFTWARE\\Policies\\Microsoft\\Windows\\CloudContent","type":"DWord","value":1},{"kind":"set","name":"DisableCloudOptimizedContent","path":"HKLM\\SOFTWARE\\Policies\\Microsoft\\Windows\\CloudContent","type":"DWord","value":1},{"kind":"set","name":"DisableConsumerAccountStateContent","path":"HKLM\\SOFTWARE\\Policies\\Microsoft\\Windows\\CloudContent","type":"DWord","value":1}],"id":"privacy.disable_consumer_experiences","lowend":false,"max":0,"min":10240,"name":"Disable Microsoft consumer experiences","power":false},
{"actions":[{"kind":"set","name":"ContentDeliveryAllowed","path":"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\ContentDeliveryManager","type":"DWord","value":0},{"kind":"set","name":"FeatureManagementEnabled","path":"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\ContentDeliveryManager","type":"DWord","value":0},{"kind":"set","name":"OemPreInstalledAppsEnabled","path":"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\ContentDeliveryManager","type":"DWord","value":0},{"kind":"set","name":"PreInstalledAppsEnabled","path":"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\ContentDeliveryManager","type":"DWord","value":0},{"kind":"set","name":"PreInstalledAppsEverEnabled","path":"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\ContentDeliveryManager","type":"DWord","value":0},{"kind":"set","name":"RotatingLockScreenEnabled","path":"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\ContentDeliveryManager","type":"DWord","value":0},{"kind":"set","name":"RotatingLockScreenOverlayEnabled","path":"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\ContentDeliveryManager","type":"DWord","value":0},{"kind":"set","name":"SilentInstalledAppsEnabled","path":"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\ContentDeliveryManager","type":"DWord","value":0},{"kind":"set","name":"SlideshowEnabled","path":"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\ContentDeliveryManager","type":"DWord","value":0},{"kind":"set","name":"SoftLandingEnabled","path":"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\ContentDeliveryManager","type":"DWord","value":0},{"kind":"set","name":"SubscribedContent-310093Enabled","path":"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\ContentDeliveryManager","type":"DWord","value":0},{"kind":"set","name":"SubscribedContent-314563Enabled","path":"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\ContentDeliveryManager","type":"DWord","value":0},{"kind":"set","name":"SubscribedContent-338388Enabled","path":"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\ContentDeliveryManager","type":"DWord","value":0},{"kind":"set","name":"SubscribedContent-338389Enabled","path":"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\ContentDeliveryManager","type":"DWord","value":0},{"kind":"set","name":"SubscribedContent-338393Enabled","path":"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\ContentDeliveryManager","type":"DWord","value":0},{"kind":"set","name":"SubscribedContent-353694Enabled","path":"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\ContentDeliveryManager","type":"DWord","value":0},{"kind":"set","name":"SubscribedContent-353696Enabled","path":"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\ContentDeliveryManager","type":"DWord","value":0},{"kind":"set","name":"SubscribedContent-353698Enabled","path":"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\ContentDeliveryManager","type":"DWord","value":0},{"kind":"set","name":"SubscribedContentEnabled","path":"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\ContentDeliveryManager","type":"DWord","value":0},{"kind":"set","name":"SystemPaneSuggestionsEnabled","path":"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\ContentDeliveryManager","type":"DWord","value":0}],"id":"privacy.disable_suggestions_and_ads","lowend":false,"max":0,"min":10240,"name":"Disable suggestions and promoted content","power":false},
{"actions":[{"kind":"set","name":"DisableSearchBoxSuggestions","path":"HKCU\\Software\\Policies\\Microsoft\\Windows\\Explorer","type":"DWord","value":1},{"kind":"set","name":"AllowCortana","path":"HKLM\\SOFTWARE\\Policies\\Microsoft\\Windows\\Windows Search","type":"DWord","value":0}],"id":"privacy.disable_search_web_results","lowend":false,"max":0,"min":10240,"name":"Disable web results and suggestions in search","power":false},
{"actions":[{"kind":"set","name":"IsMSACloudSearchEnabled","path":"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\SearchSettings","type":"DWord","value":0},{"kind":"set","name":"IsAADCloudSearchEnabled","path":"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\SearchSettings","type":"DWord","value":0}],"id":"privacy.disable_cloud_search","lowend":false,"max":0,"min":19041,"name":"Disable cloud content in search","power":false},
{"actions":[{"kind":"set","name":"IsDynamicSearchBoxEnabled","path":"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\SearchSettings","type":"DWord","value":0},{"kind":"set","name":"GleamEnabled","path":"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Search","type":"DWord","value":0},{"kind":"set","name":"WeatherEnabled","path":"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Search","type":"DWord","value":0},{"kind":"set","name":"HolidayEnabled","path":"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Search","type":"DWord","value":0}],"id":"privacy.disable_search_highlights","lowend":false,"max":0,"min":19041,"name":"Disable search highlights","power":false},
{"actions":[{"kind":"set","name":"AllowLinguisticDataCollection","path":"HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Policies\\TextInput","type":"DWord","value":0},{"kind":"set","name":"RestrictImplicitInkCollection","path":"HKCU\\Software\\Microsoft\\InputPersonalization","type":"DWord","value":1},{"kind":"set","name":"RestrictImplicitTextCollection","path":"HKCU\\Software\\Microsoft\\InputPersonalization","type":"DWord","value":1},{"kind":"set","name":"HarvestContacts","path":"HKCU\\Software\\Microsoft\\InputPersonalization\\TrainedDataStore","type":"DWord","value":0},{"kind":"set","name":"AcceptedPrivacyPolicy","path":"HKCU\\Software\\Microsoft\\Personalization\\Settings","type":"DWord","value":0}],"id":"privacy.disable_inking_typing_collection","lowend":false,"max":0,"min":10240,"name":"Stop collecting inking and typing data","power":false},
{"actions":[{"kind":"set","name":"TailoredExperiencesWithDiagnosticDataEnabled","path":"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Privacy","type":"DWord","value":0},{"kind":"set","name":"Value","path":"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\CPSS\\Store\\TailoredExperiencesWithDiagnosticDataEnabled","type":"DWord","value":0}],"id":"privacy.disable_tailored_experiences","lowend":false,"max":0,"min":15063,"name":"Disable tailored experiences","power":false},
{"actions":[{"kind":"set","name":"HttpAcceptLanguageOptOut","path":"HKCU\\Control Panel\\International\\User Profile","type":"DWord","value":1}],"id":"privacy.disable_language_list_access","lowend":false,"max":0,"min":0,"name":"Don't share your language list with websites","power":false},
{"actions":[{"kind":"set","name":"DisableMFUTracking","path":"HKCU\\Software\\Policies\\Microsoft\\Windows\\EdgeUI","type":"DWord","value":1},{"kind":"set","name":"DisableMFUTracking","path":"HKLM\\SOFTWARE\\Policies\\Microsoft\\Windows\\EdgeUI","type":"DWord","value":1}],"id":"privacy.disable_app_launch_tracking","lowend":false,"max":0,"min":0,"name":"Disable app launch tracking","power":false},
{"actions":[{"kind":"set","name":"AgentActivationEnabled","path":"HKCU\\Software\\Microsoft\\Speech_OneCore\\Settings\\VoiceActivation\\UserPreferenceForAllApps","type":"DWord","value":0},{"kind":"set","name":"AgentActivationLastUsed","path":"HKCU\\Software\\Microsoft\\Speech_OneCore\\Settings\\VoiceActivation\\UserPreferenceForAllApps","type":"DWord","value":0}],"id":"privacy.disable_voice_activation","lowend":false,"max":0,"min":0,"name":"Disable voice activation for apps","power":false},
{"actions":[{"kind":"set","name":"Value","path":"HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\appDiagnostics","type":"String","value":"Deny"}],"id":"privacy.deny_app_diagnostics","lowend":false,"max":0,"min":0,"name":"Block apps from reading app diagnostics","power":false},
{"actions":[{"kind":"set","name":"AllowOnlineTips","path":"HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Policies\\Explorer","type":"DWord","value":0}],"id":"privacy.disable_online_tips_in_settings","lowend":false,"max":0,"min":16299,"name":"Disable online tips in Settings","power":false},
{"actions":[{"kind":"set","name":"fAllowToGetHelp","path":"HKLM\\SYSTEM\\CurrentControlSet\\Control\\Remote Assistance","type":"DWord","value":0}],"id":"system.disable_remote_assistance","lowend":false,"max":0,"min":0,"name":"Disable Remote Assistance","power":false},
{"actions":[{"kind":"set","name":"DisableAutomaticRestartSignOn","path":"HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Policies\\System","type":"DWord","value":1}],"id":"system.disable_restart_auto_sign_in","lowend":false,"max":0,"min":18362,"name":"Don't auto sign in after updates","power":false},
{"actions":[{"kind":"set","name":"HideFileExt","path":"HKCU\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced","type":"DWord","value":0}],"id":"system.show_file_extensions","lowend":false,"max":0,"min":0,"name":"Show file name extensions","power":false},
{"actions":[{"kind":"set","name":"NoDriveTypeAutoRun","path":"HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Policies\\Explorer","type":"DWord","value":255},{"kind":"set","name":"NoAutorun","path":"HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Policies\\Explorer","type":"DWord","value":1},{"kind":"set","name":"NoAutoplayfornonVolume","path":"HKLM\\SOFTWARE\\Policies\\Microsoft\\Windows\\Explorer","type":"DWord","value":1},{"kind":"set","name":"DisableAutoplay","path":"HKCU\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Explorer\\AutoplayHandlers","type":"DWord","value":1}],"id":"system.disable_autoplay","lowend":false,"max":0,"min":0,"name":"Disable AutoPlay and AutoRun","power":false},
{"actions":[{"kind":"set","name":"Enabled","path":"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Notifications\\Settings\\Windows.SystemToast.Suggested","type":"DWord","value":0},{"kind":"set","name":"ScoobeSystemSettingEnabled","path":"HKCU\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\UserProfileEngagement","type":"DWord","value":0},{"kind":"set","name":"Enabled","path":"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Notifications\\Settings\\Windows.SystemToast.StartupApp","type":"DWord","value":0},{"kind":"set","name":"Enabled","path":"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Notifications\\Settings\\windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel","type":"DWord","value":0},{"kind":"set","name":"Enabled","path":"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Notifications\\Settings\\Microsoft.SkyDrive.Desktop","type":"DWord","value":0},{"kind":"set","name":"Enabled","path":"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Notifications\\Settings\\Windows.SystemToast.AutoPlay","type":"DWord","value":0},{"kind":"set","name":"EnableAccountNotifications","path":"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\SystemSettings\\AccountNotifications","type":"DWord","value":0},{"kind":"set","name":"DstNotification","path":"HKCU\\Control Panel\\TimeDate","type":"DWord","value":0}],"id":"system.disable_windows_nags","lowend":false,"max":0,"min":0,"name":"Disable Windows tips and setup nags","power":false},
{"actions":[{"kind":"set","name":"Disabled","path":"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\SmartActionPlatform\\SmartClipboard","type":"DWord","value":1}],"id":"system.disable_suggested_actions","lowend":false,"max":0,"min":22621,"name":"Disable suggested actions","power":false},
{"actions":[{"kind":"set","name":"EnableTransparency","path":"HKCU\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize","type":"DWord","value":0}],"id":"visual.disable_transparency","lowend":false,"max":0,"min":10240,"name":"Disable transparency effects","power":false},
{"actions":[{"kind":"set","name":"Start_TrackDocs","path":"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced","type":"DWord","value":0},{"kind":"set","name":"Start_RecoPersonalizedSites","path":"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced","type":"DWord","value":0},{"kind":"set","name":"Start_IrisRecommendations","path":"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced","type":"DWord","value":0},{"kind":"set","name":"Start_AccountNotifications","path":"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced","type":"DWord","value":0},{"kind":"set","name":"HideRecentlyAddedApps","path":"HKLM\\SOFTWARE\\Policies\\Microsoft\\Windows\\Explorer","type":"DWord","value":1},{"kind":"set","name":"HideRecentlyAddedApps","path":"HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Policies\\Explorer","type":"DWord","value":1},{"kind":"set","name":"ShowOrHideMostUsedApps","path":"HKLM\\SOFTWARE\\Policies\\Microsoft\\Windows\\Explorer","type":"DWord","value":2}],"id":"visual.start_menu_no_recommendations","lowend":false,"max":0,"min":22000,"name":"Stop Start showing recent files and recommendations","power":false},
{"actions":[{"kind":"set","name":"ShowFrequent","path":"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer","type":"DWord","value":0},{"kind":"set","name":"ShowCloudFilesInQuickAccess","path":"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer","type":"DWord","value":0}],"id":"visual.explorer_hide_frequent_and_cloud_files","lowend":false,"max":0,"min":0,"name":"Hide frequent folders and Office.com files in File Explorer","power":false},
{"actions":[{"kind":"set","name":"ShowSyncProviderNotifications","path":"HKCU\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced","type":"DWord","value":0}],"id":"visual.explorer_hide_sync_provider_ads","lowend":false,"max":0,"min":0,"name":"Hide OneDrive and sync provider notices in File Explorer","power":false},
{"actions":[{"kind":"set","name":"VisualFXSetting","path":"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\VisualEffects","type":"DWord","value":3},{"kind":"set","name":"UserPreferencesMask","path":"HKCU\\Control Panel\\Desktop","type":"Binary","value":"9012038012000000"},{"kind":"set","name":"MinAnimate","path":"HKCU\\Control Panel\\Desktop\\WindowMetrics","type":"String","value":"0"},{"kind":"set","name":"TaskbarAnimations","path":"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced","type":"DWord","value":0},{"kind":"set","name":"EnableAeroPeek","path":"HKCU\\Software\\Microsoft\\Windows\\DWM","type":"DWord","value":0},{"kind":"set","name":"AlwaysHibernateThumbnails","path":"HKCU\\Software\\Microsoft\\Windows\\DWM","type":"DWord","value":0},{"kind":"set","name":"IconsOnly","path":"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced","type":"DWord","value":0},{"kind":"set","name":"ListviewAlphaSelect","path":"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced","type":"DWord","value":0},{"kind":"set","name":"DragFullWindows","path":"HKCU\\Control Panel\\Desktop","type":"String","value":"0"},{"kind":"set","name":"FontSmoothing","path":"HKCU\\Control Panel\\Desktop","type":"String","value":"2"},{"kind":"set","name":"ListviewShadow","path":"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced","type":"DWord","value":0}],"id":"visual.best_performance_visual_effects","lowend":true,"max":0,"min":0,"name":"Turn off most visual effects","power":false}
]
'@
# </catalog>

$Folder = Join-Path $env:USERPROFILE 'pc-tune-easy'
$BackupFile = Join-Path $Folder 'backup.json'
$ResultFile = Join-Path $Folder 'result.txt'
$UndoScript = Join-Path $Folder 'undo.ps1'
$HelpPage = 'https://icemunkz.github.io/leantune/easy.html#broken'
$Lines = New-Object System.Collections.Generic.List[string]

function Add-Line([string]$Text) { $Lines.Add($Text); Write-Host $Text }

# --- Registry (always the 64-bit view) ---------------------------------------
function Open-Reg([string]$Path, [bool]$Write) {
    $hive, $sub = $Path -split '\\', 2
    $root = switch ($hive) { 'HKCU' { 'CurrentUser' } 'HKLM' { 'LocalMachine' } default { throw "Unknown registry root: $hive" } }
    $base = [Microsoft.Win32.RegistryKey]::OpenBaseKey($root, 'Registry64')
    if ($Write) { $base.CreateSubKey($sub) } else { $base.OpenSubKey($sub) }
}

# Values are kept as plain numbers and text (binary as hex) so they survive JSON.
function Get-Reg([string]$Path, [string]$Name) {
    $key = Open-Reg $Path $false
    if ($null -eq $key) { return [pscustomobject]@{ existed = $false; type = ''; value = $null } }
    try {
        if (@($key.GetValueNames()) -notcontains $Name) { return [pscustomobject]@{ existed = $false; type = ''; value = $null } }
        $type = $key.GetValueKind($Name).ToString()
        $value = $key.GetValue($Name, $null, 'DoNotExpandEnvironmentNames')
        if ($value -is [byte[]]) { $value = [BitConverter]::ToString($value).Replace('-', '') }
        [pscustomobject]@{ existed = $true; type = $type; value = $value }
    } finally { $key.Close() }
}

function Set-Reg([string]$Path, [string]$Name, [string]$Type, $Value) {
    $data = switch ($Type) {
        'DWord' { [BitConverter]::ToInt32([BitConverter]::GetBytes([int64]$Value), 0) }
        'QWord' { [int64]$Value }
        'MultiString' { , [string[]]@($Value) }
        'Binary' {
            $hex = [string]$Value
            $bytes = New-Object byte[] ($hex.Length / 2)
            for ($i = 0; $i -lt $bytes.Length; $i++) { $bytes[$i] = [Convert]::ToByte($hex.Substring($i * 2, 2), 16) }
            , $bytes
        }
        default { [string]$Value }
    }
    $key = Open-Reg $Path $true
    try { $key.SetValue($Name, $data, $Type) } finally { $key.Close() }
}

function Remove-Reg([string]$Path, [string]$Name) {
    if (-not (Get-Reg $Path $Name).existed) { return }
    $key = Open-Reg $Path $true
    try { $key.DeleteValue($Name, $false) } finally { $key.Close() }
}

function Test-SameValue($A, $B) {
    if ($A.existed -ne $B.existed) { return $false }
    if (-not $A.existed) { return $true }
    ($A.type -eq $B.type) -and ((@($A.value) -join "`n") -ceq (@($B.value) -join "`n"))
}

function Get-Task([string]$Path) {
    $cut = $Path.LastIndexOf('\') + 1
    Get-ScheduledTask -TaskPath $Path.Substring(0, $cut) -TaskName $Path.Substring($cut) -ErrorAction SilentlyContinue
}

# --- Looking at the PC -------------------------------------------------------
$Os = Get-CimInstance Win32_OperatingSystem
$Computer = Get-CimInstance Win32_ComputerSystem
$Build = [int]$Os.BuildNumber
$RamGB = [math]::Round($Computer.TotalPhysicalMemory / 1GB)
$HasBattery = [bool](Get-CimInstance Win32_Battery -ErrorAction SilentlyContinue)

function Get-BlueScreens {
    $since = (Get-Date).AddDays(-7)
    @(Get-WinEvent -FilterHashtable @{ LogName = 'System'; ProviderName = 'Microsoft-Windows-WER-SystemErrorReporting'; Id = 1001; StartTime = $since } -ErrorAction SilentlyContinue).Count
}

# A reason not to touch this PC, or nothing.
function Get-StopReason {
    if ($Os.ProductType -ne 1) { return 'This is a server, not a normal PC.' }
    if ($Build -lt 19041) { return 'This version of Windows is too old for Easy mode. Run Windows Update first.' }
    if ($Computer.PartOfDomain) { return 'This is a work or school PC. Ask the people who run it.' }
    $join = try { (& "$env:SystemRoot\System32\dsregcmd.exe" /status) -join "`n" } catch { '' }
    if ($join -match '(AzureAdJoined|EnterpriseJoined)\s*:\s*YES') { return 'This is a work or school PC. Ask the people who run it.' }
    foreach ($k in 'HKCU:\Software', 'HKLM:\SOFTWARE', 'HKLM:\SOFTWARE\WOW6432Node') {
        $apps = Get-ItemProperty "$k\Microsoft\Windows\CurrentVersion\Uninstall\*" -ErrorAction SilentlyContinue
        if ($apps | Where-Object { $_.PSObject.Properties['DisplayName'] -and $_.DisplayName -like 'Leantune*' }) {
            return 'The Leantune app is on this PC. Open it and click Optimize my PC instead. Use the app or the AI, not both.'
        }
    }
    if ((Get-BlueScreens) -ge 2) { return "This PC has crashed with a blue screen more than once this week. Fix that first: $HelpPage" }
}

function Get-Tweaks {
    $all = ConvertFrom-Json $TweakJson
    foreach ($t in $all) {
        if ($Build -lt $t.min -or ($t.max -and $Build -gt $t.max)) { continue }
        if ($t.power -and $HasBattery) { continue }
        if ($t.lowend -and $RamGB -gt 8) { continue }
        if ($t.id -eq 'input.disable_pointer_acceleration' -and $Skips -contains 'mouse') { continue }
        $t
    }
}

# Apps that don't need to start with Windows. Everything else is left alone:
# security, sound, graphics, touchpad, Wi-Fi, cloud backup, anti-cheat.
$StartupOk = '^(Steam|Discord|DiscordPTB|DiscordCanary|EpicGamesLauncher|Spotify|Spotify Web Helper|GogGalaxy|EADM|Battle\.net|RiotClient|Skype for Desktop|com\.squirrel\.Teams\.Teams|MicrosoftEdgeAutoLaunch_.*|GoogleChromeAutoLaunch_.*|Opera( GX)? (Browser Assistant|Stable)|CCleaner Smart Cleaning|uTorrent|ut|BitTorrent)$'

function Get-StartupApps {
    $cv = 'Software\Microsoft\Windows\CurrentVersion'
    foreach ($s in @(
            @{ run = "HKCU\$cv\Run"; ok = "HKCU\$cv\Explorer\StartupApproved\Run" },
            @{ run = "HKLM\$cv\Run"; ok = "HKLM\$cv\Explorer\StartupApproved\Run" },
            @{ run = 'HKLM\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run'; ok = "HKLM\$cv\Explorer\StartupApproved\Run32" })) {
        $key = Open-Reg $s.run $false
        if ($null -eq $key) { continue }
        foreach ($name in $key.GetValueNames()) {
            if (-not $name) { continue }
            $state = Get-Reg $s.ok $name
            # An odd first byte means it was turned off in Task Manager or Settings.
            $on = -not ($state.existed -and $state.type -eq 'Binary' -and $state.value.Length -ge 2 -and ([Convert]::ToByte($state.value.Substring(0, 2), 16) -band 1))
            [pscustomobject]@{ name = $name; path = $s.ok; on = $on; canTurnOff = ($on -and $name -match $StartupOk) }
        }
        $key.Close()
    }
}

# Files over a week old in the temporary folders. Never follows links.
function Get-OldTempFiles {
    $limit = (Get-Date).AddDays(-7)
    $clock = [Diagnostics.Stopwatch]::StartNew()
    foreach ($root in "$env:LOCALAPPDATA\Temp", "$env:LOCALAPPDATA\CrashDumps", "$env:SystemRoot\Temp") {
        $dirs = New-Object System.Collections.Generic.Stack[System.IO.DirectoryInfo]
        $dirs.Push((New-Object System.IO.DirectoryInfo $root))
        while ($dirs.Count -and $clock.Elapsed.TotalSeconds -lt 40) {
            $dir = $dirs.Pop()
            if (-not $dir.Exists -or ($dir.Attributes -band [IO.FileAttributes]::ReparsePoint)) { continue }
            $items = try { $dir.GetFileSystemInfos() } catch { continue }
            foreach ($i in $items) {
                if ($i.Attributes -band [IO.FileAttributes]::ReparsePoint) { continue }
                if ($i -is [System.IO.DirectoryInfo]) { $dirs.Push($i) }
                elseif ($i.LastWriteTime -lt $limit -and $i.CreationTime -lt $limit) { $i }
            }
        }
    }
}

# Every registry value and task that isn't already how Easy mode wants it.
function Get-Changes {
    foreach ($t in Get-Tweaks) {
        foreach ($a in $t.actions) {
            if ($a.kind -eq 'task') {
                $task = Get-Task $a.path
                if ($task -and $task.Settings.Enabled) {
                    [pscustomobject]@{ kind = 'task'; tweak = $t.name; path = $a.path; name = ''; old = $true; want = $false }
                }
                continue
            }
            $old = Get-Reg $a.path $a.name
            if ($old.existed -and $old.type -in 'None', 'Unknown') { continue }
            $want = [pscustomobject]@{ existed = ($a.kind -eq 'set'); type = $a.type; value = $a.value }
            if (-not (Test-SameValue $old $want)) {
                [pscustomobject]@{ kind = 'reg'; tweak = $t.name; path = $a.path; name = $a.name; old = $old; want = $want }
            }
        }
    }
    if ($Skips -notcontains 'startup') {
        foreach ($s in Get-StartupApps | Where-Object { $_.canTurnOff }) {
            $stamp = [BitConverter]::ToString([BitConverter]::GetBytes([DateTime]::UtcNow.ToFileTimeUtc())).Replace('-', '')
            [pscustomobject]@{
                kind = 'reg'; tweak = "Stop $($s.name -replace '^MicrosoftEdgeAutoLaunch_.*', 'Microsoft Edge' -replace '^GoogleChromeAutoLaunch_.*', 'Google Chrome') opening with Windows"; path = $s.path; name = $s.name
                old = (Get-Reg $s.path $s.name); want = [pscustomobject]@{ existed = $true; type = 'Binary'; value = "03000000$stamp" }
            }
        }
    }
}

function Get-Screens {
    if (-not ('LeantuneScreen' -as [type])) {
        Add-Type -TypeDefinition @'
using System; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class LeantuneScreen {
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct DEVMODE {
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string DeviceName;
    public short SpecVersion, DriverVersion, Size, DriverExtra; public int Fields, PosX, PosY, Orientation, FixedOutput;
    public short Color, Duplex, YRes, TTOption, Collate;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string FormName;
    public short LogPixels; public int Bits, Width, Height, Flags, Hz, A, B, C, D, E, F, G, H; }
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct DEVICE {
    public int cb; [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string Name;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string Text; public int State;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string Id;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string Key; }
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool EnumDisplayDevicesW(string d, uint i, ref DEVICE dev, uint f);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool EnumDisplaySettingsW(string d, int m, ref DEVMODE dm);
  public static List<int[]> All() {
    var found = new List<int[]>();
    for (uint i = 0; ; i++) {
      var dev = new DEVICE(); dev.cb = Marshal.SizeOf(dev);
      if (!EnumDisplayDevicesW(null, i, ref dev, 0)) break;
      if ((dev.State & 1) == 0) continue;
      var now = new DEVMODE(); now.Size = (short)Marshal.SizeOf(now);
      if (!EnumDisplaySettingsW(dev.Name, -1, ref now)) continue;
      int best = now.Hz; var m = new DEVMODE(); m.Size = now.Size;
      for (int n = 0; EnumDisplaySettingsW(dev.Name, n, ref m); n++)
        if (m.Width == now.Width && m.Height == now.Height && m.Hz > best) best = m.Hz;
      found.Add(new[] { now.Width, now.Height, now.Hz, best });
    }
    return found;
  }
}
'@
    }
    [LeantuneScreen]::All()
}

# One line of the report. A probe that fails says so and the rest carry on.
function Add-Probe([string]$Label, [scriptblock]$Read) {
    try {
        $r = @(& $Read) -join '; '
        if ($r) { Add-Line "${Label}: $r" }
    } catch { Add-Line "${Label}: couldn't read it" }
}

function Invoke-Check {
    Add-Line 'LEANTUNE EASY MODE: CHECK (nothing was changed)'
    $stop = Get-StopReason
    if ($stop) { Add-Line "STOP: $stop"; return }
    Add-Line ''
    Add-Line 'THIS PC'
    Add-Probe 'Windows' { "$($Os.Caption) build $Build, $(if ($HasBattery) { 'laptop' } else { 'desktop' })" }
    Add-Probe 'Processor' { (Get-CimInstance Win32_Processor).Name.Trim() }
    Add-Probe 'Graphics' { Get-CimInstance Win32_VideoController | ForEach-Object { "$($_.Name), driver from $(if ($_.DriverDate) { $_.DriverDate.ToString('yyyy-MM-dd') } else { 'unknown date' })" } }
    Add-Probe 'Memory' {
        $sticks = @(Get-CimInstance Win32_PhysicalMemory)
        "$RamGB GB in $($sticks.Count) stick(s)"
        $sticks | ForEach-Object { "$("$($_.PartNumber)".Trim()) running at $($_.ConfiguredClockSpeed), reports $($_.Speed)" } | Select-Object -Unique
    }
    Add-Probe 'Drives' { Get-PhysicalDisk | ForEach-Object { "$($_.FriendlyName) ($($_.MediaType), health $($_.HealthStatus))" } }
    Add-Probe 'Free space' { Get-CimInstance Win32_LogicalDisk -Filter 'DriveType=3' | Where-Object Size | ForEach-Object { "$($_.DeviceID) $([math]::Round($_.FreeSpace / 1GB)) GB free ($([math]::Round(100 * $_.FreeSpace / $_.Size))%)" } }
    Add-Probe 'Screens' { Get-Screens | ForEach-Object { "$($_[0])x$($_[1]) at $($_[2]) Hz, highest $($_[3]) Hz" } }
    Add-Line ''
    Add-Line 'THINGS THAT CAUSE LAG OR STUTTER'
    Add-Probe 'Memory in use' { "$([math]::Round(100 - 100 * $Os.FreePhysicalMemory / $Os.TotalVisibleMemorySize))%" }
    Add-Probe 'Using the most memory' { Get-Process | Group-Object ProcessName | ForEach-Object { [pscustomobject]@{ n = $_.Name; mb = [math]::Round(($_.Group | Measure-Object WorkingSet64 -Sum).Sum / 1MB) } } | Sort-Object mb -Descending | Select-Object -First 6 | ForEach-Object { "$($_.n) $($_.mb) MB" } }
    Add-Probe 'Antivirus' { (Get-CimInstance -Namespace root/SecurityCenter2 -ClassName AntivirusProduct).displayName | Select-Object -Unique }
    Add-Probe 'Page file' { if ($Computer.AutomaticManagedPagefile) { 'managed by Windows (good)' } elseif (Get-CimInstance Win32_PageFileUsage) { 'set by hand' } else { 'TURNED OFF (bad)' } }
    Add-Probe 'Power plan' { ((& "$env:SystemRoot\System32\powercfg.exe" /getactivescheme) -join ' ') -replace '^[^(]*\((.*)\)[^)]*$', '$1' }
    Add-Probe 'Network add-ons not from Microsoft' {
        $up = @(Get-NetAdapter -Physical | Where-Object Status -eq 'Up').Name
        if ($up) { Get-NetAdapterBinding -Name $up | Where-Object { $_.Enabled -and $_.ComponentID -notlike 'ms_*' } | ForEach-Object { "$($_.DisplayName) on $($_.Name)" } }
    }
    Add-Probe 'Receive Side Scaling off on' {
        $up = @(Get-NetAdapter -Physical | Where-Object { $_.Status -eq 'Up' -and $_.MediaType -eq '802.3' }).Name
        if ($up) { (Get-NetAdapterRss -Name $up -ErrorAction SilentlyContinue | Where-Object { -not $_.Enabled }).Name }
    }
    Add-Probe 'Devices with a problem' { Get-CimInstance Win32_PnPEntity | Where-Object { $_.ConfigManagerErrorCode -notin 0, 22, 45 } | ForEach-Object { "$($_.Name) (code $($_.ConfigManagerErrorCode))" } }
    Add-Probe 'Blue screens this week' { Get-BlueScreens }
    Add-Probe 'Windows is waiting for a restart' {
        $yes = (Test-Path 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Component Based Servicing\RebootPending') -or (Test-Path 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\WindowsUpdate\Auto Update\RebootRequired')
        if ($yes) { 'yes' } else { 'no' }
    }
    Add-Line ''
    Add-Line 'WHAT EASY MODE WOULD CHANGE'
    $todo = @(Get-Changes)
    $names = @($todo.tweak | Select-Object -Unique)
    foreach ($n in $names) { Add-Line "- $n" }
    if (-not $names) { Add-Line '- Nothing. It is all set already.' }
    $old = @(Get-OldTempFiles)
    Add-Line "- Delete temporary files over a week old: $([math]::Round((($old | Measure-Object Length -Sum).Sum) / 1MB)) MB (this one can't be undone)"
    $left = @(Get-StartupApps | Where-Object { $_.on -and -not $_.canTurnOff }).name
    if ($left) { Add-Line "Also start with Windows, left alone: $($left -join ', ')" }
    if (Test-Path -LiteralPath $BackupFile) { Add-Line 'Easy mode has been used on this PC before.' }
}

# --- Changing things ---------------------------------------------------------
function Read-Backup {
    if (-not (Test-Path -LiteralPath $BackupFile)) { return }
    (Get-Content -LiteralPath $BackupFile -Raw -Encoding UTF8 | ConvertFrom-Json).entries
}

function New-SafetyPoint {
    try { Enable-ComputerRestore -Drive "$env:SystemDrive\" } catch { }
    # Windows skips this if there's already one from the last day, which is fine.
    try { Checkpoint-Computer -Description 'Before Leantune Easy mode' -RestorePointType MODIFY_SETTINGS -WarningAction SilentlyContinue } catch { }
    $since = (Get-Date).AddHours(-24)
    $points = try { @(Get-ComputerRestorePoint | Where-Object { $_.ConvertToDateTime($_.CreationTime) -gt $since }) } catch { @() }
    $points.Count -gt 0
}

function Invoke-Apply {
    Add-Line 'LEANTUNE EASY MODE: APPLY'
    $stop = Get-StopReason
    if ($stop) { Add-Line "STOP: $stop"; Add-Line 'Nothing was changed.'; return }

    Write-Host 'Making a restore point. This can take a minute...'
    if (-not (New-SafetyPoint)) {
        Add-Line 'STOP: Windows could not make a restore point, so nothing was changed.'
        Add-Line 'Fix: Start > type "Create a restore point" > Configure > Turn on system protection > OK. Then try again.'
        return
    }
    Add-Line 'Restore point: ready.'

    $todo = @(Get-Changes)
    # The oldest saved value wins, so running this twice can't lose the originals.
    $entries = New-Object System.Collections.Generic.List[object]
    $seen = @{}
    foreach ($e in @(Read-Backup)) { if ($e) { $entries.Add($e); $seen["$($e.kind)|$($e.path)|$($e.name)"] = $true } }
    foreach ($c in $todo) {
        $id = "$($c.kind)|$($c.path)|$($c.name)"
        if (-not $seen[$id]) { $entries.Add([pscustomobject]@{ kind = $c.kind; path = $c.path; name = $c.name; old = $c.old }); $seen[$id] = $true }
    }
    if ($entries.Count) {
        $json = ConvertTo-Json -InputObject @{ version = 1; entries = $entries.ToArray() } -Depth 6
        [IO.File]::WriteAllText("$BackupFile.new", $json, (New-Object Text.UTF8Encoding $true))
        Move-Item -LiteralPath "$BackupFile.new" -Destination $BackupFile -Force
        if ($PSCommandPath -ne $UndoScript) { Copy-Item -LiteralPath $PSCommandPath -Destination $UndoScript -Force }
        $desktopFile = Join-Path ([Environment]::GetFolderPath('Desktop')) 'UNDO PC TUNE.cmd'
        if ((Test-Path -LiteralPath $desktopFile) -and (Get-Content -LiteralPath $desktopFile -Raw) -notmatch 'pc-tune-easy') {
            Add-Line 'STOP: there is an older UNDO PC TUNE file on the desktop. Double-click it, restart, delete it, then try again.'
            Add-Line 'Nothing was changed.'
            return
        }
        [IO.File]::WriteAllText($desktopFile, "@echo off`r`npowershell.exe -NoProfile -ExecutionPolicy Bypass -File `"%USERPROFILE%\pc-tune-easy\undo.ps1`" -Do Undo -Launched`r`n", [Text.Encoding]::ASCII)
        # Nothing changes until the undo is known to cover all of it.
        $saved = @{}
        foreach ($e in @(Read-Backup)) { $saved["$($e.kind)|$($e.path)|$($e.name)"] = $true }
        $missing = @($todo | Where-Object { -not $saved["$($_.kind)|$($_.path)|$($_.name)"] })
        if ($missing.Count -or -not (Test-Path -LiteralPath $UndoScript) -or -not (Test-Path -LiteralPath $desktopFile)) {
            Add-Line 'STOP: the undo file could not be made. Nothing was changed.'
            return
        }
        Add-Line 'Undo: ready (UNDO PC TUNE on the desktop).'
    }

    $failed = @{}
    foreach ($c in $todo) {
        Write-Host "  $($c.tweak)"
        try {
            if ($c.kind -eq 'task') {
                Get-Task $c.path | Disable-ScheduledTask | Out-Null
                if ((Get-Task $c.path).Settings.Enabled) { throw 'it did not stick' }
            } else {
                if ($c.want.existed) { Set-Reg $c.path $c.name $c.want.type $c.want.value } else { Remove-Reg $c.path $c.name }
                if (-not (Test-SameValue (Get-Reg $c.path $c.name) $c.want)) { throw 'it did not stick' }
            }
        } catch { $failed[$c.tweak] = $true }
    }
    $names = @($todo.tweak | Select-Object -Unique)
    Add-Line "Changed: $(@($names | Where-Object { -not $failed[$_] }).Count)"
    foreach ($n in $names) { if (-not $failed[$n]) { Add-Line "- $n" } }
    if ($failed.Count) {
        Add-Line "Windows blocked all or part of these. That's fine, leave them: $(@($failed.Keys) -join '; ')"
    }
    if ($Skips -notcontains 'clean') {
        $bytes = 0
        foreach ($f in @(Get-OldTempFiles)) { try { $n = $f.Length; $f.Delete(); $bytes += $n } catch { } }
        Add-Line "Old temporary files deleted: $([math]::Round($bytes / 1MB)) MB"
    }
    Add-Line 'Not touched: Microsoft Defender, Windows Update, drivers, the BIOS.'
    Add-Line 'DONE. Restart the PC now.'
}

function Invoke-Undo {
    Add-Line 'LEANTUNE EASY MODE: UNDO'
    $entries = @(Read-Backup | Where-Object { $_ })
    if (-not $entries) { Add-Line 'There is nothing to undo.'; return }
    $bad = 0
    foreach ($e in $entries) {
        try {
            if ($e.kind -eq 'task') {
                $task = Get-Task $e.path
                if ($task -and -not $task.Settings.Enabled) { $task | Enable-ScheduledTask | Out-Null }
            } elseif (-not (Test-SameValue (Get-Reg $e.path $e.name) $e.old)) {
                if ($e.old.existed) { Set-Reg $e.path $e.name $e.old.type $e.old.value } else { Remove-Reg $e.path $e.name }
                if (-not (Test-SameValue (Get-Reg $e.path $e.name) $e.old)) { throw 'it did not stick' }
            }
        } catch { $bad++; Add-Line "Could not put back: $($e.path) $($e.name)" }
    }
    Add-Line "Put back: $($entries.Count - $bad) of $($entries.Count) settings."
    if ($bad) { Add-Line "If the PC still isn't right, use System Restore: $HelpPage"; return }
    Move-Item -LiteralPath $BackupFile -Destination (Join-Path $Folder "backup-undone-$(Get-Date -Format yyyyMMdd-HHmmss).json")
    Add-Line 'DONE. Restart the PC now.'
}

# --- Running it --------------------------------------------------------------
function Save-Result {
    [IO.File]::WriteAllText("$ResultFile.new", ($Lines -join "`r`n") + "`r`n", (New-Object Text.UTF8Encoding $true))
    Move-Item -LiteralPath "$ResultFile.new" -Destination $ResultFile -Force
}

function Wait-Result {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while ($clock.Elapsed.TotalSeconds -lt 90) {
        if (Test-Path -LiteralPath $ResultFile) { Get-Content -LiteralPath $ResultFile -Encoding UTF8; return }
        Start-Sleep -Milliseconds 500
    }
    'STILL WAITING. Click Yes if Windows is asking, then run this script again with -Do Result.'
}

# Only these words count, whatever was typed.
$Skips = @('startup', 'clean', 'mouse' | Where-Object { ($Skip -split '[,\s]+') -contains $_ })
$Me = [Security.Principal.WindowsIdentity]::GetCurrent()
$IsAdmin = ([Security.Principal.WindowsPrincipal]$Me).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)

if ($Do -eq 'Check') { Invoke-Check; return }
if ($Do -eq 'Result') { Wait-Result; return }

if ($PSScriptRoot -ne $Folder) { "STOP: this script has to be in $Folder. Nothing was changed."; return }

if (-not $Launched) {
    if ($Do -eq 'Apply') {
        $stop = Get-StopReason
        if ($stop) { "STOP: $stop"; 'Nothing was changed.'; return }
    }
    if (Test-Path -LiteralPath $ResultFile) { Remove-Item -LiteralPath $ResultFile }
    $run = Join-Path $Folder 'run.cmd'
    $file = Split-Path -Leaf $PSCommandPath
    $skipArg = if ($Skips) { " -Skip $($Skips -join ',')" } else { '' }
    [IO.File]::WriteAllText($run, "@echo off`r`npowershell.exe -NoProfile -ExecutionPolicy Bypass -File `"%~dp0$file`" -Do $Do$skipArg -Sid $($Me.User.Value) -Launched`r`n", [Text.Encoding]::ASCII)
    Start-Process explorer.exe -ArgumentList "`"$run`""
    Wait-Result
    return
}

$fromDesktop = -not $Sid
if (-not $IsAdmin) {
    $skipArg = if ($Skips) { " -Skip $($Skips -join ',')" } else { '' }
    $sidArg = if ($Sid) { " -Sid $($Me.User.Value)" } else { '' }
    try {
        Start-Process powershell.exe -Verb RunAs -ArgumentList "-NoProfile -ExecutionPolicy Bypass -File `"$PSCommandPath`" -Do $Do$skipArg$sidArg -Launched"
    } catch {
        Add-Line 'STOP: you clicked No, so nothing was changed.'
        Save-Result
        if ($fromDesktop) { Read-Host 'Press Enter to close' }
    }
    return
}

$lock = New-Object Threading.Mutex $false, 'Global\LeantuneEasyMode'
$mine = try { $lock.WaitOne(0) } catch [Threading.AbandonedMutexException] { $true }
if (-not $mine) { return }
Write-Host 'Leantune Easy mode is working. Leave this window open.'
try {
    if ($Sid -and $Sid -ne $Me.User.Value) {
        Add-Line "STOP: Windows ran this as a different account, so nothing was changed. Sign in to an administrator account and start again."
    } elseif ($Do -eq 'Apply') { Invoke-Apply }
    else { Invoke-Undo }
} catch {
    Add-Line "STOP: something went wrong: $($_.Exception.Message)"
    Add-Line 'If anything had changed already, double-click UNDO PC TUNE on the desktop.'
}
Save-Result
$lock.ReleaseMutex()
if ($fromDesktop) { Read-Host 'Press Enter to close' }
