// SPDX-License-Identifier: GPL-3.0-or-later
//
// Thin C layer over the OpenVR C++ API for vrturner's SteamVR backend.
// All the turning logic and maths live in Rust; this file only moves data
// between Rust and OpenVR. Matrices cross the boundary as 12 floats, row-major
// 3x4 (the layout of vr::HmdMatrix34_t).

#include <openvr/openvr.h>

#include <cstdint>
#include <cstdio>
#include <cstring>
#include <vector>

namespace {

vr::VRActionSetHandle_t g_set = vr::k_ulInvalidActionSetHandle;
vr::VRActionHandle_t g_stick = vr::k_ulInvalidActionHandle;
vr::VRInputValueHandle_t g_right = vr::k_ulInvalidInputValueHandle;

void put_err(char *err, int len, const char *msg)
{
    if (err && len > 0)
        std::snprintf(err, static_cast<size_t>(len), "%s", msg);
}

void to_floats(const vr::HmdMatrix34_t &m, float *out)
{
    std::memcpy(out, &m.m[0][0], 12 * sizeof(float));
}

vr::HmdMatrix34_t from_floats(const float *in)
{
    vr::HmdMatrix34_t m;
    std::memcpy(&m.m[0][0], in, 12 * sizeof(float));
    return m;
}

} // namespace

extern "C" {

struct SvrEvents
{
    int32_t quit;
    int32_t zero_reset;
    int32_t universe_changed;
    int32_t dashboard_on;
    int32_t dashboard_off;
    int32_t scene_changed;
};

int32_t svr_init(const char *manifest_path, char *err, int32_t errlen)
{
    vr::EVRInitError e = vr::VRInitError_None;
    vr::VR_Init(&e, vr::VRApplication_Overlay);
    if (e != vr::VRInitError_None) {
        put_err(err, errlen, vr::VR_GetVRInitErrorAsEnglishDescription(e));
        return -1;
    }
    if (!vr::VRSystem() || !vr::VRChaperoneSetup() || !vr::VRInput() || !vr::VROverlay()
        || !vr::VRApplications()) {
        put_err(err, errlen, "an OpenVR interface is missing");
        vr::VR_Shutdown();
        return -2;
    }
    vr::EVRInputError ie = vr::VRInput()->SetActionManifestPath(manifest_path);
    if (ie != vr::VRInputError_None) {
        char msg[128];
        std::snprintf(msg, sizeof msg, "SetActionManifestPath failed: EVRInputError %d", ie);
        put_err(err, errlen, msg);
        vr::VR_Shutdown();
        return -3;
    }
    vr::VRInput()->GetActionSetHandle("/actions/turn", &g_set);
    vr::VRInput()->GetActionHandle("/actions/turn/in/stick", &g_stick);
    vr::VRInput()->GetInputSourceHandle("/user/hand/right", &g_right);
    return 0;
}

void svr_shutdown()
{
    vr::VR_Shutdown();
}

// Blocks until the compositor starts its next frame, or timeout_ms passes.
// Returns the EVROverlayError (0 = OK).
int32_t svr_wait_frame(uint32_t timeout_ms)
{
    return static_cast<int32_t>(vr::VROverlay()->WaitFrameSync(timeout_ms));
}

void svr_poll_events(SvrEvents *ev)
{
    std::memset(ev, 0, sizeof *ev);
    vr::VREvent_t e;
    while (vr::VRSystem()->PollNextEvent(&e, sizeof e)) {
        switch (e.eventType) {
        case vr::VREvent_Quit:
            vr::VRSystem()->AcknowledgeQuit_Exiting();
            ev->quit = 1;
            break;
        case vr::VREvent_StandingZeroPoseReset:
        case vr::VREvent_SeatedZeroPoseReset:
            ev->zero_reset = 1;
            break;
        case vr::VREvent_ChaperoneUniverseHasChanged:
            ev->universe_changed = 1;
            break;
        case vr::VREvent_DashboardActivated:
            ev->dashboard_on = 1;
            break;
        case vr::VREvent_DashboardDeactivated:
            ev->dashboard_off = 1;
            break;
        case vr::VREvent_SceneApplicationChanged:
            ev->scene_changed = 1;
            break;
        default:
            break;
        }
    }
}

// Reads the turn stick. Returns 0 on success, or the EVRInputError.
// *active is 0 when no binding feeds the action (e.g. the controller is off).
int32_t svr_read_stick(float *x, float *y, int32_t *active)
{
    *x = 0.0f;
    *y = 0.0f;
    *active = 0;
    vr::VRActiveActionSet_t set {};
    set.ulActionSet = g_set;
    set.ulRestrictedToDevice = vr::k_ulInvalidInputValueHandle;
    set.nPriority = 0; // never take the stick away from the game
    vr::EVRInputError e = vr::VRInput()->UpdateActionState(&set, sizeof set, 1);
    if (e != vr::VRInputError_None)
        return static_cast<int32_t>(e);
    vr::InputAnalogActionData_t d {};
    e = vr::VRInput()->GetAnalogActionData(g_stick, &d, sizeof d, g_right);
    if (e != vr::VRInputError_None)
        return static_cast<int32_t>(e);
    *x = d.x;
    *y = d.y;
    *active = d.bActive ? 1 : 0;
    return 0;
}

// universe: 0 = seated, 1 = standing, 2 = raw and uncalibrated.
// Returns 1 if the headset pose is valid.
int32_t svr_hmd_pose(int32_t universe, float *out12)
{
    vr::TrackedDevicePose_t pose[1];
    vr::VRSystem()->GetDeviceToAbsoluteTrackingPose(static_cast<vr::ETrackingUniverseOrigin>(universe),
                                                     0.0f, pose, 1);
    if (!pose[0].bPoseIsValid)
        return 0;
    to_floats(pose[0].mDeviceToAbsoluteTracking, out12);
    return 1;
}

// seated: 0 = standing zero pose, 1 = seated zero pose. Returns 1 on success.
int32_t svr_get_working_zero(int32_t seated, float *out12)
{
    vr::HmdMatrix34_t m;
    bool ok = seated ? vr::VRChaperoneSetup()->GetWorkingSeatedZeroPoseToRawTrackingPose(&m)
                     : vr::VRChaperoneSetup()->GetWorkingStandingZeroPoseToRawTrackingPose(&m);
    if (!ok)
        return 0;
    to_floats(m, out12);
    return 1;
}

void svr_set_working_zero(int32_t seated, const float *in12)
{
    vr::HmdMatrix34_t m = from_floats(in12);
    if (seated)
        vr::VRChaperoneSetup()->SetWorkingSeatedZeroPoseToRawTrackingPose(&m);
    else
        vr::VRChaperoneSetup()->SetWorkingStandingZeroPoseToRawTrackingPose(&m);
}

// Copies up to max_quads collision-bound quads (4 corners x xyz = 12 floats
// each, standing space) and returns how many quads the working copy has.
uint32_t svr_get_working_bounds(float *out, uint32_t max_quads)
{
    uint32_t count = 0;
    vr::VRChaperoneSetup()->GetWorkingCollisionBoundsInfo(nullptr, &count);
    if (count == 0 || max_quads == 0)
        return count;
    std::vector<vr::HmdQuad_t> quads(count);
    if (!vr::VRChaperoneSetup()->GetWorkingCollisionBoundsInfo(quads.data(), &count))
        return 0;
    uint32_t n = count < max_quads ? count : max_quads;
    for (uint32_t q = 0; q < n; ++q)
        for (int c = 0; c < 4; ++c)
            for (int k = 0; k < 3; ++k)
                out[q * 12 + c * 3 + k] = quads[q].vCorners[c].v[k];
    return count;
}

void svr_set_working_bounds(const float *in, uint32_t count)
{
    std::vector<vr::HmdQuad_t> quads(count);
    for (uint32_t q = 0; q < count; ++q)
        for (int c = 0; c < 4; ++c)
            for (int k = 0; k < 3; ++k)
                quads[q].vCorners[c].v[k] = in[q * 12 + c * 3 + k];
    vr::VRChaperoneSetup()->SetWorkingCollisionBoundsInfo(quads.data(), count);
}

void svr_show_preview()
{
    vr::VRChaperoneSetup()->ShowWorkingSetPreview();
}

// Drops our changes: the working copy goes back to the live configuration and
// our preview is withdrawn. Never writes anything to disk.
void svr_revert()
{
    vr::VRChaperoneSetup()->RevertWorkingCopy();
    vr::VRChaperoneSetup()->HideWorkingSetPreview();
}

// Writes "<model> (<controller type>, <manufacturer>)" for a tracked device into
// buf. Device 0 is the headset.
void svr_device_summary(uint32_t device, char *buf, int32_t len)
{
    if (len <= 0)
        return;
    char model[128] = "", type[64] = "", maker[64] = "";
    vr::IVRSystem *sys = vr::VRSystem();
    if (device >= vr::k_unMaxTrackedDeviceCount || !sys->IsTrackedDeviceConnected(device)) {
        std::snprintf(buf, static_cast<size_t>(len), "(not connected)");
        return;
    }
    sys->GetStringTrackedDeviceProperty(device, vr::Prop_ModelNumber_String, model, sizeof model);
    sys->GetStringTrackedDeviceProperty(device, vr::Prop_ControllerType_String, type, sizeof type);
    sys->GetStringTrackedDeviceProperty(device, vr::Prop_ManufacturerName_String, maker, sizeof maker);
    std::snprintf(buf, static_cast<size_t>(len), "%s (%s, %s)", model, type, maker);
}

uint32_t svr_right_hand_index()
{
    return vr::VRSystem()->GetTrackedDeviceIndexForControllerRole(vr::TrackedControllerRole_RightHand);
}

// Writes an application's display name (e.g. "DOOM VFR") into buf.
void svr_app_name(const char *app_key, char *buf, int32_t len)
{
    if (len <= 0)
        return;
    buf[0] = '\0';
    vr::EVRApplicationError err = vr::VRApplicationError_None;
    vr::VRApplications()->GetApplicationPropertyString(app_key, vr::VRApplicationProperty_Name_String, buf,
                                                       static_cast<uint32_t>(len), &err);
    if (err != vr::VRApplicationError_None)
        buf[0] = '\0';
}

// Writes the scene application's key (e.g. "steam.app.650000") into buf.
// Returns 0 if there is no scene application.
int32_t svr_scene_app_key(char *buf, int32_t len)
{
    if (len <= 0)
        return 0;
    buf[0] = '\0';
    uint32_t pid = vr::VRApplications()->GetCurrentSceneProcessId();
    if (pid == 0)
        return 0;
    vr::VRApplications()->GetApplicationKeyByProcessId(pid, buf, static_cast<uint32_t>(len));
    return buf[0] != '\0';
}

} // extern "C"
