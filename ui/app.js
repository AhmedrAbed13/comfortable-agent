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
let agentConnected = false;
let taskSending = false;
let observerActive = false;
let controlActive = false;
let controlAvailable = false;
let controlRequesting = false;
let pendingActions = null;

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
  $("includeScreen").disabled = !agentConnected || !captureActive;
  $("observationGoal").disabled = !agentConnected || !captureActive || observerActive;
  $("startObservationButton").disabled = !agentConnected || !captureActive || observerActive;
  $("stopObservationButton").disabled = !observerActive;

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
      observerActive = false;
      $("observationStatus").textContent = "Screen stream ended; live feed to agent stopped.";
      renderCaptureState();
    });

    await listen("agent-observation", (event) => {
      if (typeof event.payload === "string" && event.payload.trim()) {
        addChatMessage("assistant", event.payload);
      }
    });

    await listen("observation-error", (event) => {
      observerActive = false;
      $("observationStatus").textContent = "Live feed stopped because the agent connection reported an error.";
      renderCaptureState();
      if (event.payload) showToast(String(event.payload), "error");
    });

    await listen("observation-ended", () => {
      observerActive = false;
      $("observationStatus").textContent = "Live feed to agent is off. Screen sharing may remain active.";
      renderCaptureState();
    });

    captureListenersReady = true;
  } catch (error) {
    showToast(`Could not initialize screen events: ${String(error)}`, "error");
  }
}

function setAgentConnected(connected) {
  agentConnected = connected;
  $("agentState").textContent = connected ? "READY" : "DISCONNECTED";
  $("agentState").className = connected ? "state-pill connected" : "state-pill neutral";
  $("taskInput").disabled = !connected || taskSending;
  $("sendTaskButton").disabled = !connected || taskSending;
  $("includeScreen").disabled = !connected || !captureActive;
  $("taskStatus").textContent = connected
    ? (captureActive ? "OpenCode connected · screen stream available" : "OpenCode connected")
    : "Connect OpenCode to begin";
  $("observationGoal").disabled = !connected || !captureActive || observerActive;
  $("startObservationButton").disabled = !connected || !captureActive || observerActive;
  $("stopObservationButton").disabled = !observerActive;
  $("connectButton").disabled = connected;
  $("connectButton").textContent = connected ? "Agent connected" : "Connect OpenCode";
}

function parseActionProposal(rawText) {
  const match = rawText.match(/<COMFORTABLE_ACTIONS>([\s\S]*?)<\/COMFORTABLE_ACTIONS>/);
  if (!match) return { text: rawText, actions: null };

  const text = rawText.replace(match[0], "").trim();
  try {
    const actions = JSON.parse(match[1]);
    if (!Array.isArray(actions) || actions.length < 1 || actions.length > 20) {
      throw new Error("The action list must contain 1–20 items.");
    }
    const validKeys = new Set(["enter", "return", "tab", "escape", "esc", "backspace", "delete", "space", "up", "down", "left", "right", "home", "end", "pageup", "pagedown"]);
    for (const action of actions) {
      if (!action || typeof action !== "object") throw new Error("Invalid action object.");
      if (action.type === "open_app") {
        if (!["files", "browser", "terminal"].includes(String(action.app))) throw new Error("Unsupported application.");
      } else if (action.type === "run_command") {
        const safeCommands = new Set(["pwd", "ls", "ls -la", "whoami", "uname -a", "df -h", "free -h", "date", "git --version", "cargo --version", "rustc --version", "node --version", "npm --version", "python3 --version", "opencode --version"]);
        if (typeof action.command !== "string" || !safeCommands.has(action.command)) throw new Error("Command is not on the built-in safe-command list.");
      } else if (action.type === "move") {
        if (!Number.isInteger(action.x) || !Number.isInteger(action.y) || action.x < 0 || action.y < 0 || action.x > 20000 || action.y > 20000) throw new Error("Invalid pointer coordinates.");
      } else if (action.type === "click") {
        if (!["left", "right", "middle"].includes(String(action.button).toLowerCase())) throw new Error("Unsupported mouse button.");
      } else if (action.type === "scroll") {
        if (!["up", "down", "left", "right"].includes(String(action.direction).toLowerCase()) || !Number.isInteger(action.amount) || action.amount < 1 || action.amount > 12) throw new Error("Invalid scroll action.");
      } else if (action.type === "type") {
        if (typeof action.text !== "string" || action.text.length > 160 || action.text.includes("\0")) throw new Error("Invalid text action.");
      } else if (action.type === "key") {
        if (!validKeys.has(String(action.key).toLowerCase())) throw new Error("Unsupported key.");
      } else {
        throw new Error("Unsupported action type.");
      }
    }
    return { text, actions };
  } catch (error) {
    return { text: text ? text + "\n\n" : "", actions: null, error: String(error) };
  }
}

function describeAction(action) {
  if (action.type === "open_app") return `Open app: ${action.app}`;
  if (action.type === "run_command") return `Run approved command: ${action.command}`;
  if (action.type === "move") return `Move pointer to ( ${action.x}, ${action.y} )`;
  if (action.type === "click") return `Click ${action.button} mouse button`;
  if (action.type === "scroll") return `Scroll ${action.direction} ${action.amount} step(s)`;
  if (action.type === "type") return `Type: “${action.text}”`;
  if (action.type === "key") return `Press ${action.key}`;
  return "Unknown action";
}

function renderActionApproval() {
  const panel = $("actionApproval");
  panel.hidden = !pendingActions;
  $("approveActionsButton").disabled = !controlActive || !pendingActions;
  if (!pendingActions) return;
  $("actionSummary").textContent = `${pendingActions.length} proposed action(s). Review every click, typed text, app launch, and exact command before execution.`;
  const list = $("actionList");
  list.replaceChildren();
  pendingActions.forEach((action) => {
    const item = document.createElement("li");
    item.textContent = describeAction(action);
    list.appendChild(item);
  });
}

function renderControlState() {
  $("controlState").textContent = controlActive ? "ACTIVE" : controlRequesting ? "REQUESTING" : "DISABLED";
  $("controlState").className = controlActive ? "state-pill connected" : "state-pill neutral";
  $("enableControlButton").disabled = !controlAvailable || controlActive || controlRequesting;
  $("stopControlButton").disabled = !controlActive;
  $("controlStatus").textContent = controlActive
    ? "Active · every agent action still needs your approval."
    : controlRequesting
      ? "Waiting for the Linux permission dialog…"
      : controlAvailable
        ? "Off · no input access is active."
        : "Unavailable · this experimental input path requires Wayland.";
  renderActionApproval();
}

async function enableDesktopControl() {
  if (!invoke || controlActive || controlRequesting) return;
  controlRequesting = true;
  renderControlState();
  try {
    const message = await invoke("start_desktop_control");
    controlActive = true;
    showToast(message, "success");
  } catch (error) {
    controlActive = false;
    showToast(String(error), "error");
  } finally {
    controlRequesting = false;
    renderControlState();
  }
}

async function emergencyStopControl() {
  if (!invoke) return;
  try {
    const message = await invoke("stop_desktop_control");
    controlActive = false;
    controlRequesting = false;
    pendingActions = null;
    showToast(message, "success");
  } catch (error) {
    showToast(String(error), "error");
  } finally {
    renderControlState();
  }
}

async function approveActionPlan() {
  if (!invoke || !controlActive || !pendingActions) return;
  const actions = pendingActions;
  $("approveActionsButton").disabled = true;
  $("rejectActionsButton").disabled = true;
  try {
    const message = await invoke("execute_approved_actions", { actions });
    pendingActions = null;
    if (message) addChatMessage("assistant", message, "action-result");
    showToast("Approved action plan completed.", "success");
  } catch (error) {
    showToast(String(error), "error");
  } finally {
    $("rejectActionsButton").disabled = false;
    renderControlState();
  }
}

function rejectActionPlan() {
  pendingActions = null;
  renderControlState();
  showToast("The proposed action plan was rejected.");
}

function addChatMessage(role, text, extraClass = "") {
  $("chatWelcome")?.remove();
  let displayText = text;
  if (role === "assistant" && typeof text === "string") {
    const proposal = parseActionProposal(text);
    displayText = proposal.text;
    if (proposal.actions) {
      pendingActions = proposal.actions;
      renderActionApproval();
    } else if (proposal.error) {
      displayText += `\n\n[Action proposal was not accepted: ${proposal.error}]`;
    }
  }
  const node = document.createElement("div");
  node.className = `chat-message ${role} ${extraClass}`.trim();
  node.textContent = displayText;
  $("chatHistory").appendChild(node);
  $("chatHistory").scrollTop = $("chatHistory").scrollHeight;
  return node;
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
    setAgentConnected(Boolean(result.opencodeSessionConnected));
    if (!result.opencodeSessionConnected && connected) {
      $("agentState").textContent = "SERVER READY";
      $("agentState").className = "state-pill connected";
    }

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

    $("connectButton").disabled = Boolean(result.opencodeSessionConnected) || (!result.opencodeInstalled && !connected);
    $("stopButton").disabled = !result.opencodeServerOwned;

    captureAvailable = Boolean(result.xdgPortalAvailable && result.pipewireAvailable);
    controlAvailable = result.sessionType === "wayland";
    renderControlState();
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

async function startLiveObservation() {
  if (!invoke || !agentConnected || !captureActive || observerActive) return;
  const objective = $("observationGoal").value.trim();
  if (!objective) {
    showToast("Describe what the agent should watch for.", "error");
    return;
  }

  $("startObservationButton").disabled = true;
  $("observationStatus").textContent = "Connecting the live PipeWire feed to OpenCode…";
  try {
    const message = await invoke("start_live_observation", { objective });
    observerActive = true;
    $("observationStatus").textContent = "LIVE TO AGENT · up to 2 fresh frames/sec, limited by model speed.";
    renderCaptureState();
    showToast(message, "success");
  } catch (error) {
    observerActive = false;
    $("observationStatus").textContent = "Live feed could not be started.";
    renderCaptureState();
    showToast(String(error), "error");
  }
}

async function stopLiveObservation() {
  if (!invoke || !observerActive) return;
  $("stopObservationButton").disabled = true;
  try {
    const message = await invoke("stop_live_observation");
    observerActive = false;
    $("observationStatus").textContent = "Live feed to agent is off. Screen sharing remains active.";
    renderCaptureState();
    showToast(message, "success");
  } catch (error) {
    showToast(String(error), "error");
    renderCaptureState();
  }
}

async function connectOpenCode() {
  $("connectButton").disabled = true;
  $("connectionMessage").textContent = "Starting or checking OpenCode…";
  try {
    const serverMessage = await invoke("start_opencode_server");
    $("connectionMessage").textContent = "Creating your OpenCode session…";
    const sessionMessage = await invoke("connect_agent_session");
    setAgentConnected(true);
    $("connectionMessage").textContent = "OpenCode session is ready.";
    showToast(`${serverMessage} ${sessionMessage}`, "success");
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


async function sendTask(event) {
  event.preventDefault();
  if (!agentConnected || taskSending) return;

  const input = $("taskInput");
  const prompt = input.value.trim();
  if (!prompt) return;

  const includeScreen = $("includeScreen").checked && captureActive && $("screenImage").src;
  const screenshot = includeScreen ? $("screenImage").src : null;

  addChatMessage("user", prompt + (screenshot ? "\n\n[Current screen attached]" : ""));
  const pending = addChatMessage("assistant", "Working on your task…", "pending");
  input.value = "";
  taskSending = true;
  setAgentConnected(true);
  $("taskInput").disabled = true;
  $("sendTaskButton").disabled = true;
  $("taskStatus").textContent = "Agent is working…";

  try {
    const response = await invoke("send_agent_message", {
      prompt,
      screenshotDataUrl: screenshot
    });
    pending.remove();
    addChatMessage("assistant", response || "The agent completed without a text reply.");
  } catch (error) {
    pending.remove();
    addChatMessage("assistant", String(error), "error");
  } finally {
    taskSending = false;
    setAgentConnected(agentConnected);
    $("taskInput").focus();
    $("taskStatus").textContent = captureActive
      ? "OpenCode connected · screen available"
      : "OpenCode connected";
  }
}
$("refreshButton").addEventListener("click", refreshDiagnostics);
$("startCaptureButton").addEventListener("click", startScreenCapture);
$("stopCaptureButton").addEventListener("click", stopScreenCapture);
$("connectButton").addEventListener("click", connectOpenCode);
$("stopButton").addEventListener("click", stopOpenCode);
$("taskForm").addEventListener("submit", sendTask);
$("startObservationButton").addEventListener("click", startLiveObservation);
$("stopObservationButton").addEventListener("click", stopLiveObservation);
$("enableControlButton").addEventListener("click", enableDesktopControl);
$("stopControlButton").addEventListener("click", emergencyStopControl);
$("approveActionsButton").addEventListener("click", approveActionPlan);
$("rejectActionsButton").addEventListener("click", rejectActionPlan);
renderControlState();

installCaptureListeners();
refreshDiagnostics();
