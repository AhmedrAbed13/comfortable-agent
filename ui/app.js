const invoke = window.__TAURI__?.core?.invoke;
const listen = window.__TAURI__?.event?.listen;
const $ = (id) => document.getElementById(id);

let toastTimer;
let captureListenersReady = false;
let captureAvailable = false;
let captureActive = false;
let captureRequesting = false;
let frameCount = 0;
let frameWindowStarted = Date.now();

function showToast(message, kind = "info") {
  const toast = $("toast");
  toast.textContent = message;
  toast.dataset.kind = kind;
  toast.classList.add("visible");
  window.clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => toast.classList.remove("visible"), 4800);
}

function setCheck(id, ok, detail) {
  $(id).textContent = detail;
  $(id).className = ok ? "diag-check good" : "diag-check bad";
}

function renderCaptureState() {
  const stage = document.querySelector(".screen-stage");
  stage.classList.toggle("is-streaming", captureActive);

  $("captureState").textContent = captureActive
    ? "LIVE"
    : captureRequesting
      ? "REQUESTING"
      : "NOT SHARING";
  $("captureState").className = captureActive
    ? "state-pill connected"
    : "state-pill neutral";

  $("startCaptureButton").disabled =
    !invoke || !captureAvailable || captureActive || captureRequesting;
  $("stopCaptureButton").disabled =
    !invoke || (!captureActive && !captureRequesting);

  $("screenStatusText").innerHTML = captureActive
    ? "<i></i> Screen stream active"
    : captureRequesting
      ? "<i></i> Waiting for Linux permission…"
      : "<i></i> Waiting for your permission";

  if (!captureActive) {
    $("screenImage").removeAttribute("src");
    if (!captureRequesting) {
      $("screenFrameRate").textContent = captureAvailable
        ? "PIPEWIRE · READY WHEN APPROVED"
        : "SCREEN SHARING NOT AVAILABLE";
    }
  }
}

async function installCaptureListeners() {
  if (captureListenersReady || !listen) return;

  try {
    await listen("screen-frame", (event) => {
      if (typeof event.payload !== "string" || !event.payload.startsWith("data:image/jpeg;base64,")) {
        showToast("Received an invalid screen frame.", "error");
        return;
      }

      $("screenImage").src = event.payload;
      captureRequesting = false;
      captureActive = true;
      renderCaptureState();

      frameCount += 1;
      const now = Date.now();
      const elapsed = now - frameWindowStarted;
      if (elapsed >= 1000) {
        $("screenFrameRate").textContent =
          `LIVE VIEW · ~${Math.round((frameCount * 1000) / elapsed)} FPS`;
        frameCount = 0;
        frameWindowStarted = now;
      }
    });

    await listen("screen-error", (event) => {
      captureActive = false;
      captureRequesting = false;
      renderCaptureState();
      if (event.payload) showToast(String(event.payload), "error");
    });

    await listen("screen-ended", () => {
      captureActive = false;
      captureRequesting = false;
      renderCaptureState();
    });

    captureListenersReady = true;
  } catch (error) {
    showToast(`Could not initialize screen events: ${String(error)}`, "error");
  }
}

async function refreshDiagnostics() {
  if (!invoke) {
    $("appStateText").textContent = "Open the desktop app";
    $("refreshLabel").textContent = "Browser preview";
    $("startCaptureButton").disabled = true;
    $("stopCaptureButton").disabled = true;
    $("connectButton").disabled = true;
    $("stopButton").disabled = true;
    return;
  }

  $("appStateText").textContent = "Checking your system";
  $("refreshLabel").textContent = "Checking…";
  $("refreshButton").disabled = true;

  try {
    const result = await invoke("get_diagnostics");

    $("osValue").textContent = result.operatingSystem || "Unknown";
    $("sessionValue").textContent = [result.desktopEnvironment, result.sessionType]
      .filter(Boolean)
      .join(" · ");
    $("portalValue").textContent = result.xdgPortalAvailable ? "Available" : "Not detected";
    $("pipewireValue").textContent = result.pipewireAvailable
      ? "Installed"
      : "Not found in PATH";

    setCheck("osCheck", result.operatingSystem === "linux", result.operatingSystem === "linux" ? "✓" : "!");
    setCheck("sessionCheck", result.sessionType !== "unknown", result.sessionType !== "unknown" ? "✓" : "!");
    setCheck("portalCheck", result.xdgPortalAvailable, result.xdgPortalAvailable ? "✓" : "!");
    setCheck("pipewireCheck", result.pipewireAvailable, result.pipewireAvailable ? "✓" : "!");

    $("appStateText").textContent =
      result.operatingSystem === "linux" ? "Linux environment detected" : "Platform check complete";
    $("refreshLabel").textContent = "Just now";

    const connected = result.opencodeServerReachable;
    $("agentState").textContent = connected ? "SERVER REACHABLE" : "DISCONNECTED";
    $("agentState").className = connected ? "state-pill connected" : "state-pill neutral";

    if (result.opencodeServerReachable && !result.opencodeServerOwned) {
      $("connectionMessage").textContent =
        "An OpenCode server is already running outside this app.";
    } else if (result.opencodeInstalled) {
      $("connectionMessage").textContent = result.opencodeVersion
        ? `Detected: ${result.opencodeVersion}`
        : "OpenCode is installed.";
    } else {
      $("connectionMessage").textContent = "OpenCode was not found in the app's PATH.";
    }

    $("connectButton").disabled = !result.opencodeInstalled || connected;
    $("stopButton").disabled = !result.opencodeServerOwned;

    captureAvailable = Boolean(result.xdgPortalAvailable && result.pipewireAvailable);
    if (!captureAvailable && !captureActive && !captureRequesting) {
      $("screenStatusText").innerHTML = "<i></i> Portal or PipeWire is not available";
    }
    renderCaptureState();
  } catch (error) {
    $("appStateText").textContent = "Diagnostics unavailable";
    $("refreshLabel").textContent = "Check failed";
    showToast(String(error), "error");
  } finally {
    $("refreshButton").disabled = false;
  }
}

async function startScreenCapture() {
  if (!invoke || !captureAvailable || captureActive || captureRequesting) return;

  captureRequesting = true;
  renderCaptureState();

  try {
    const message = await invoke("start_screen_capture");
    showToast(message, "success");
  } catch (error) {
    captureRequesting = false;
    renderCaptureState();
    showToast(String(error), "error");
  }
}

async function stopScreenCapture() {
  if (!invoke || (!captureActive && !captureRequesting)) return;

  $("stopCaptureButton").disabled = true;
  try {
    const message = await invoke("stop_screen_capture");
    captureActive = false;
    captureRequesting = false;
    renderCaptureState();
    showToast(message, "success");
  } catch (error) {
    showToast(String(error), "error");
    renderCaptureState();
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
$("startCaptureButton").addEventListener("click", startScreenCapture);
$("stopCaptureButton").addEventListener("click", stopScreenCapture);
$("connectButton").addEventListener("click", connectOpenCode);
$("stopButton").addEventListener("click", stopOpenCode);

installCaptureListeners();
refreshDiagnostics();
