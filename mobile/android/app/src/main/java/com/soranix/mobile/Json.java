package com.soranix.mobile;

import org.json.JSONException;
import org.json.JSONObject;

/**
 * A JSON object whose put() does not throw (Android's own makes every caller catch a JSONException
 * that a name and a value can't cause): what Capacitor's JSObject was, for the answers to the page.
 */
final class Json extends JSONObject {
    Json() { super(); }

    static Json from(JSONObject o) {
        Json j = new Json();
        if (o == null) return j;
        for (java.util.Iterator<String> it = o.keys(); it.hasNext(); ) { String k = it.next(); j.put(k, o.opt(k)); }
        return j;
    }

    /** The text, or null if there is none (as JSObject's was; JSONObject's throws). */
    @Override public String getString(String name) { return has(name) && !isNull(name) ? optString(name) : null; }
    String getString(String name, String fallback) { return has(name) && !isNull(name) ? optString(name) : fallback; }
    /** The flag, or null if there is none. */
    Boolean getBool(String name) { Object v = opt(name); return v instanceof Boolean ? (Boolean) v : null; }

    @Override public Json put(String name, Object value) { try { super.put(name, value); } catch (JSONException e) { /* only a NaN or an infinity; nothing to say */ } return this; }
    @Override public Json put(String name, boolean value) { try { super.put(name, value); } catch (JSONException e) { } return this; }
    @Override public Json put(String name, int value) { try { super.put(name, value); } catch (JSONException e) { } return this; }
    @Override public Json put(String name, long value) { try { super.put(name, value); } catch (JSONException e) { } return this; }
    @Override public Json put(String name, double value) { try { super.put(name, value); } catch (JSONException e) { } return this; }
}
