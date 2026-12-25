"""Read local MIoT properties for the Tauri backend."""

import json
import logging
import math
import os
import re
import secrets
import sys

# Union of the readable properties in the cuco.plug.v3 v1 and v2 specifications.
PROPERTIES = {
    11: ("energy_counter", "real_power"),
    1: ("manufacturer", "model", "device_id", "firmware", "serial_number"),
    2: ("on", "power_on_state", "fault"),
    3: (None, "indicator_mode", "indicator_start", "indicator_end"),
    4: ("charge_protection", "charge_power", "charge_duration"),
    5: ("cycle_enabled", "cycle_settings"),
    7: ("physical_lock",),
    8: ("countdown_enabled", "countdown_duration", "countdown_remaining"),
    9: ("power_limit_enabled", "power_limit_w"),
    10: ("overuse_alert", "daily_alert_threshold", "monthly_alert_threshold"),
    12: ("switch_count", "temperature"),
    13: ("indicator",),
    14: ("charge_power_extended", "charge_duration_extended"),
    15: ("power_limit_extended_w",),
}


def sanitize_property(request, response, token):
    row = dict(request)
    if response is None:
        return {**row, "status": "missing"}
    code = response.get("code")
    if type(code) is not int:
        return {**row, "status": "invalid_code"}
    row["code"] = code
    if code != 0:
        return {**row, "status": "device_error"}
    if "value" not in response:
        return {**row, "status": "missing_value"}
    value = response["value"]
    if request["did"] in ("device_id", "serial_number", "cycle_settings"):
        return {**row, "status": "redacted"}
    if type(value) is str:
        if request["did"] in ("manufacturer", "model", "firmware") and token.lower() not in value.lower():
            if re.fullmatch(r"[a-zA-Z0-9._ -]{1,64}", value):
                return {**row, "status": "ok", "value": value}
        return {**row, "status": "redacted"}
    if type(value) is bool or type(value) is int and abs(value) < 2**53 or type(value) is float and math.isfinite(value):
        return {**row, "status": "ok", "value": value}
    return {**row, "status": "invalid_value"}


def diagnostic(device, token, device_error, communication_error):
    rows = []
    for siid, names in PROPERTIES.items():
        requests = [
            {"did": name, "siid": siid, "piid": piid}
            for piid, name in enumerate(names, 1) if name is not None
        ]
        try:
            response = device.send("get_properties", requests, retry_count=0)
        except device_error as error:
            code = error.code if type(error.code) is int else None
            rows.extend({**request, "status": "device_error", "code": code} for request in requests)
            continue
        except (TimeoutError, communication_error) as error:
            status = "timeout" if isinstance(error, TimeoutError) or isinstance(error.__cause__, TimeoutError) else "unavailable"
            rows.extend({**request, "status": status} for request in requests)
            continue
        if not isinstance(response, list):
            rows.extend({**request, "status": "invalid_response"} for request in requests)
            continue
        for request in requests:
            match = next((item for item in response if isinstance(item, dict) and item.get("did") == request["did"]), None)
            rows.append(sanitize_property(request, match, token))
    return {"status": "reply", "result": rows}


def read(is_diagnostic):
    # The library can log handshake data at debug level.
    logging.disable(logging.CRITICAL)
    try:
        from miio.exceptions import DeviceError, DeviceException
        from miio.miioprotocol import MiIOProtocol
    except ImportError:
        return {"status": "missing_library"}

    try:
        token = os.environ["MIJIA_PLUG_TOKEN"]
        device = MiIOProtocol(
            os.environ["MIJIA_PLUG_IP"], token,
            start_id=secrets.randbelow(9998),
            timeout=0.8 if is_diagnostic else 2,
        )
        device.send_handshake(retry_count=0)
        if is_diagnostic:
            return diagnostic(device, token, DeviceError, DeviceException)
        result = device.send(
            "get_properties", [
                {"did": "real_power", "siid": 11, "piid": 2},
                {"did": "on", "siid": 2, "piid": 1},
            ],
            retry_count=0,
        )
        return {"status": "reply", "result": result}
    except DeviceError as error:
        code = error.code if type(error.code) is int else None
        return {"status": "device_error", "code": code}
    except TimeoutError:
        return {"status": "timeout"}
    except DeviceException as error:
        if isinstance(error.__cause__, TimeoutError):
            return {"status": "timeout"}
        return {"status": "unavailable"}


if __name__ == "__main__":
    print(json.dumps(read(sys.argv[1:] == ["diagnostics"])))
