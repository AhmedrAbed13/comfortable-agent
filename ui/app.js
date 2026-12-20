const invoke = window.__TAURI__?.core?.invoke;

const $ = (id) => document.getElementById(id);
let toastTimer;

function showToast(message, kind = "info") {
  const toast = $("toast");
  toast.textContent = message;
  toast.dataset.kind = kind;
  toast.classList.add("visible");
  window.clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => toast.classList.remove("visible"), 4600);
}

function setCheck(id, ok, detail) {
  $(id).textContent = detail;
  $(id).className = ok ? "diag-check good" : "diag-check bad";
}

async function refreshDiagnostics() {
  if (!invoke) {
    $("appStateText").textContent = "Open the desktop app";
    $("refreshLabel").textContent = "Browser preview";
    showToast("Diagnostics are available inside the installed Tauri desktop app.");
    return;
  }

  $("appStateText").textContent = "Checking your system";
  $("refreshLabel").textContent = "Checking…";
  $("refreshButton").disabled = true;

  try {
    const result = await invoke("get_diagnostics");
    $("osValue").textContent = result.operatingSystem || "Unknown";
    $("sessionValue").textContent = [result.desktopEnvironment, result.sessionType].filter(Boolean).join(" · ");
    $("portalValue").textContent = result.xdgPortalAvailable ? "Available" : "Not detected";
    $("pipewireValue").textContent = result.pipewireAvailable ? "Installed" : "Not found in PATH";

    setCheck("osCheck", result.operatingSystem === "linux", result.operatingSystem === "linux" ? "✓" : "!");
    setCheck("sessionCheck", result.sessionType !== "unknown", result.sessionType !== "unknown" ? "✓" : "!");
    setCheck("portalCheck", result.xdgPortalAvailable, result.xdgPortalAvailable ? "✓" : "!");
    setCheck("pipewireCheck", result.pipewireAvailable, result.pipewireAvailable ? "✓" : "!");

    $("appStateText").textContent = result.operatingSystem === "linux" ? "Linux environment detected" : "Platform check complete";
    $("refreshLabel").textContent = "Just now";

    const connected = result.opencodeServerReachable;
    $("agentState").textContent = connected ? "SERVER REACHABLE" : "DISCONNECTED";
    $("agentState").className = connected ? "state-pill connected" : "state-pill neutral";

    if (result.opencodeServerReachable && !result.opencodeServerOwned) {\n      $("connectionMessage").textContent = "An OpenCode server is already running outside this app.";\n    } else if (result.opencodeInstalled) {
      $("connectionMessage").textContent = result.opencodeVersion
        ? `Detected: ${result.opencodeVersion}`
        : "OpenCode is installed.";
    } else {
      $("connectionMessage").textContent = "OpenCode was not found in the app's PATH.";
    }
    $("connectButton").disabled = !result.opencodeInstalled || connected;
    $("stopButton").disabled = !result.opencodeServerOwned;
    $("captureState").textContent = "NOT SHARING";
  } catch (error) {
    $("appStateText").textContent = "Diagnostics unavailable";
    $("refreshLabel").textContent = "Check failed";
    showToast(String(error), "error");
  } finally {
    $("refreshButton").disabled = false;
  }
}

async function connectOpenCode() {
  $("connectButton").disabled = true;
  $("connectionMessage").textContent = "Starting local OpenCode server…";
  try {
    const message = await invoke("start_opencode_server");
    showToast(message, "success");
  } catch (error) {
    showToast(String(error), "error");
  } finally {
    await refreshDiagnostics();
  }
}

async function stopOpenCode() {
  $("stopButton").disabled = true;
  try {
    const message = await invoke("stop_opencode_server");
    showToast(message, "success");
  } catch (error) {
    showToast(String(error), "error");
  } finally {
    await refreshDiagnostics();
  }
}

$("refreshButton").addEventListener("click", refreshDiagnostics);
$("connectButton").addEventListener("click", connectOpenCode);
$("stopButton").addEventListener("click", stopOpenCode);

refreshDiagnostics();
