package com.soranix.mobile;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.net.URLEncoder;
import java.nio.charset.StandardCharsets;
import java.util.Base64;
import java.util.Iterator;
import java.util.List;
import java.util.Locale;
import java.util.Map;

/**
 * The page's web requests, made by Android (no browser limits on which sites it may ask): what
 * Capacitor's CapacitorHttp did for the page, without Capacitor. The page asks with
 * { url, method, headers, params, data, dataType, responseType, connectTimeout, readTimeout,
 * disableRedirects, shouldEncodeUrlParams } and gets { status, headers, url, data, error? }:
 * headers as one string per name (several values joined with ", ", as Capacitor did: the page
 * reads Set-Cookie from here; no cookie jar, the page keeps its own cookies), data as the text
 * (JSON parsed when the answer says it is JSON, or when asked for responseType json; base64 for
 * arraybuffer / blob), and error: true when the status was 4xx/5xx and the server sent a body.
 * Two differences from Capacitor, both fixes: the text is read exactly (it joined lines again and
 * dropped the last line break), and a text body goes even without a Content-Type header.
 */
final class NativeHttp {
    private NativeHttp() { }

    /** Runs the request on the calling thread. defaultUserAgent: the phone's browser's name, for a request that has none. */
    static JSONObject request(JSONObject o, String defaultUserAgent) throws IOException, JSONException {
        String method = o.optString("method", "GET").toUpperCase(Locale.ROOT);
        JSONObject headers = copy(o.optJSONObject("headers"));
        // (a web view won't let JavaScript set a request's User-Agent: the page sends it as x-cap-user-agent)
        String page = headerValue(headers, "x-cap-user-agent");
        if (page != null) { removeHeader(headers, "x-cap-user-agent"); removeHeader(headers, "user-agent"); headers.put("User-Agent", page); }
        if (headerValue(headers, "user-agent") == null && defaultUserAgent != null) headers.put("User-Agent", defaultUserAgent);

        String address = withParams(o.optString("url"), o.optJSONObject("params"), o.optBoolean("shouldEncodeUrlParams", true));
        HttpURLConnection c = (HttpURLConnection) new URL(address).openConnection();
        try {
            c.setRequestMethod(method);
            if (o.has("connectTimeout")) c.setConnectTimeout(Math.max(0, o.optInt("connectTimeout")));
            if (o.has("readTimeout")) c.setReadTimeout(Math.max(0, o.optInt("readTimeout")));
            c.setInstanceFollowRedirects(!o.optBoolean("disableRedirects", false));
            for (Iterator<String> it = headers.keys(); it.hasNext(); ) { String k = it.next(); c.setRequestProperty(k, headers.optString(k)); }

            boolean mutates = method.equals("POST") || method.equals("PUT") || method.equals("PATCH") || method.equals("DELETE");
            if (mutates && o.has("data") && !o.isNull("data")) {
                c.setDoOutput(true);
                byte[] body = bodyOf(o.get("data"), headerValue(headers, "content-type"), o.optString("dataType", null));
                try (OutputStream out = c.getOutputStream()) { out.write(body); }
            }

            int status = c.getResponseCode();
            JSONObject r = new JSONObject();
            r.put("status", status);
            r.put("headers", responseHeaders(c));
            r.put("url", c.getURL().toString());
            InputStream error = c.getErrorStream();
            if (error != null) r.put("error", true);
            r.put("data", data(c, error, o.optString("responseType", "text")));
            return r;
        } finally {
            c.disconnect();
        }
    }

    private static Object data(HttpURLConnection c, InputStream error, String responseType) throws IOException, JSONException {
        String type = c.getHeaderField("Content-Type");
        boolean json = type != null && (type.contains("application/json") || type.contains("application/vnd.api+json"));
        InputStream in = error != null ? error : c.getInputStream();
        // (Android unpacks gzip itself and drops the header; where it doesn't, this does)
        String enc = c.getContentEncoding();
        if (enc != null && enc.equalsIgnoreCase("gzip")) in = new java.util.zip.GZIPInputStream(in);
        if (error == null && !json && (responseType.equals("arraybuffer") || responseType.equals("blob")))
            return Base64.getMimeEncoder(76, "\n".getBytes()).encodeToString(readAll(in));
        String text = new String(readAll(in), StandardCharsets.UTF_8);
        if (json || (error == null && responseType.equals("json"))) return parseJson(text);
        return text;
    }

    /** A JSON text as the value it is (an object, an array, a number...); the text itself when it isn't JSON. */
    static Object parseJson(String input) {
        String t = input.trim();
        try {
            if (t.equals("null")) return JSONObject.NULL;
            if (t.equals("true")) return true;
            if (t.equals("false")) return false;
            if (t.isEmpty()) return "";
            if (t.matches("^\".*\"$")) return t.substring(1, t.length() - 1);
            if (t.matches("^-?\\d+$")) return Integer.parseInt(t);
            if (t.matches("^-?\\d+(\\.\\d+)?$")) return Double.parseDouble(t);
            try { return new JSONObject(input); } catch (JSONException e) { return new JSONArray(input); }
        } catch (JSONException | NumberFormatException e) {
            return input;
        }
    }

    private static byte[] bodyOf(Object data, String contentType, String dataType) throws JSONException {
        String type = contentType == null ? "" : contentType;
        if ("file".equals(dataType)) return Base64.getMimeDecoder().decode(String.valueOf(data));
        if (type.contains("application/x-www-form-urlencoded") && data instanceof JSONObject) {
            JSONObject f = (JSONObject) data; StringBuilder b = new StringBuilder();
            for (Iterator<String> it = f.keys(); it.hasNext(); ) {
                String k = it.next();
                if (b.length() > 0) b.append('&');
                b.append(enc(k, false)).append('=').append(enc(f.optString(k), false));
            }
            return b.toString().getBytes(StandardCharsets.UTF_8);
        }
        // (JSON or anything else: a string as it is, an object or array as JSON)
        return String.valueOf(data).getBytes(StandardCharsets.UTF_8);
    }

    private static String withParams(String url, JSONObject params, boolean encode) {
        if (params == null || params.length() == 0) return url;
        StringBuilder b = new StringBuilder(url).append(url.contains("?") ? '&' : '?');
        boolean first = true;
        for (Iterator<String> it = params.keys(); it.hasNext(); ) {
            String k = it.next(); Object v = params.opt(k);
            if (v instanceof JSONArray) { JSONArray a = (JSONArray) v; for (int i = 0; i < a.length(); i++) { if (!first) b.append('&'); b.append(part(k, encode)).append('=').append(part(a.optString(i), encode)); first = false; } continue; }
            if (!first) b.append('&');
            b.append(part(k, encode)).append('=').append(part(String.valueOf(v), encode));
            first = false;
        }
        return b.toString();
    }
    private static String part(String s, boolean encode) { return encode ? enc(s, true) : s; }
    /** URL-encoded (a space as %20 in an address, + in a form). */
    private static String enc(String s, boolean address) {
        try { String e = URLEncoder.encode(s, "UTF-8"); return address ? e.replace("+", "%20") : e; } catch (java.io.UnsupportedEncodingException e) { return s; }
    }

    private static JSONObject responseHeaders(HttpURLConnection c) throws JSONException {
        JSONObject h = new JSONObject();
        for (Map.Entry<String, List<String>> e : c.getHeaderFields().entrySet()) {
            if (e.getKey() == null) continue;   // (the status line)
            h.put(e.getKey(), String.join(", ", e.getValue()));
        }
        return h;
    }

    private static JSONObject copy(JSONObject o) throws JSONException { return o == null ? new JSONObject() : new JSONObject(o.toString()); }
    private static String headerValue(JSONObject h, String name) {
        for (Iterator<String> it = h.keys(); it.hasNext(); ) { String k = it.next(); if (k.equalsIgnoreCase(name)) return h.optString(k); }
        return null;
    }
    private static void removeHeader(JSONObject h, String name) {
        for (Iterator<String> it = h.keys(); it.hasNext(); ) { if (it.next().equalsIgnoreCase(name)) it.remove(); }
    }
    private static byte[] readAll(InputStream in) throws IOException {
        try (InputStream i = in) {
            ByteArrayOutputStream o = new ByteArrayOutputStream(); byte[] b = new byte[8192]; int n;
            while ((n = i.read(b)) > 0) o.write(b, 0, n);
            return o.toByteArray();
        }
    }
}
