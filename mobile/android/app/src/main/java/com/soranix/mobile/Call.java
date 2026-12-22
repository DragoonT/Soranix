package com.soranix.mobile;

import org.json.JSONArray;
import org.json.JSONObject;

/**
 * One call from the page to Android (what Capacitor's PluginCall was): its arguments, read with a
 * default, and its answer, once: resolve with a result (or none), or reject with a reason.
 */
class Call {
    private final JSONObject args;
    private final PageBridge.Reply reply;

    Call(JSONObject args, PageBridge.Reply reply) {
        this.args = args == null ? new JSONObject() : args;
        this.reply = reply;
    }

    String getString(String key, String fallback) { return args.has(key) && !args.isNull(key) ? args.optString(key, fallback) : fallback; }
    String getString(String key) { return getString(key, null); }

    Integer getInt(String key, Integer fallback) { return args.has(key) && !args.isNull(key) ? Integer.valueOf(args.optInt(key)) : fallback; }

    Double getDouble(String key, Double fallback) { return args.has(key) && !args.isNull(key) ? Double.valueOf(args.optDouble(key)) : fallback; }

    Boolean getBoolean(String key, Boolean fallback) {
        if (!args.has(key) || args.isNull(key)) return fallback;
        Object v = args.opt(key);
        return v instanceof Boolean ? (Boolean) v : fallback;
    }

    JSONArray getArray(String key) { return args.optJSONArray(key); }

    JSONObject getObject(String key) { return args.optJSONObject(key); }

    void resolve() { reply.resolve(new JSONObject()); }

    void resolve(JSONObject result) { reply.resolve(result == null ? new JSONObject() : result); }

    void reject(String message) { reply.reject(message, null); }

    void reject(String message, String code) { reply.reject(message, code); }
}
