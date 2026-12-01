package auth

import (
	"bytes"
	"database/sql"
	"encoding/json"
	"net"
	"net/http"
	"net/url"
	"os"
	"os/exec"
	"path/filepath"
	"sync/atomic"
	"syscall"
	"testing"
	"time"

	"github.com/pquerna/otp/totp"
)

// make test-rust supplies prebuilt Rust binaries. Go produces actual legacy credentials;
// no keys or databases from the working directory are used as test fixtures.
func TestRustUpgradeContract(t *testing.T) {
	bin := os.Getenv("AUTH_TEST_RUST_BIN")
	if bin == "" {
		t.Skip("运行 make test-rust 以验证跨语言兼容性")
	}
	ctl := filepath.Join(bin, "authctl")
	server := filepath.Join(bin, "auth-server")
	c := newTest(t)
	uid := c.setup()
	legacy := c.a.cfg.DataDir
	stage := filepath.Join(t.TempDir(), "rust")
	pw := "admin-password-123"
	email := "admin@example.com"
	app := c.app("fixture")
	key := c.makeKey(app, "auth:register", "auth:login", "session:read")
	c.key = key
	c.request("POST", "/v1/auth/register", map[string]string{"email": "member@example.test", "password": pw, "name": "Member"}, 201)
	bearer := c.request("POST", "/v1/auth/login", map[string]string{"email": "member@example.test", "password": pw}, 200)["access_token"].(string)
	secret := c.request("POST", "/api/2fa/setup", map[string]string{"password": pw}, 200)["secret"].(string)
	code, err := totp.GenerateCode(secret, time.Now())
	if err != nil {
		t.Fatal(err)
	}
	codes := c.request("POST", "/api/2fa/enable", map[string]string{"code": code}, 200)["backup_codes"].([]any)
	login := func(code string) map[string]string {
		return map[string]string{"email": email, "password": pw, "code": code}
	}
	c.request("POST", "/api/auth/login", login(codes[0].(string)), 200)
	resetToken, err := c.a.newRecovery(uid)
	if err != nil {
		t.Fatal(err)
	}
	cfg := oauthConfig{Enabled: true, ClientID: "fixture-client", ClientSecret: "fixture-only-secret", Revision: "revision"}
	payload, err := json.Marshal(cfg)
	if err != nil {
		t.Fatal(err)
	}
	if _, err = c.a.db.Exec("INSERT INTO settings VALUES('oauth.google',?)", c.a.seal(string(payload))); err != nil {
		t.Fatal(err)
	}
	const redirect = "https://client.example.test/callback"
	if _, err = c.a.db.Exec("INSERT INTO application_oauth VALUES(?,?)", app, `["`+redirect+`"]`); err != nil {
		t.Fatal(err)
	}
	if _, err = c.a.db.Exec("INSERT INTO oauth_identities VALUES('google','subject',?,?,?,?)", uid, email, now(), id()); err != nil {
		t.Fatal(err)
	}
	security, err := c.a.oauthSecurity(uid)
	if err != nil {
		t.Fatal(err)
	}
	grant, verifier := token(), token()
	// In-flight browser authorizations can straddle the Go → Rust restart.
	browser := token()
	callbackStates := []string{token(), token()}
	for index, state := range callbackStates {
		fingerprint := oauthConfigHash(cfg)
		if index == 1 {
			fingerprint = "retired-revision"
		}
		if err = c.a.saveOAuthFlow(state, "google", "authorize", hash(browser), oauthFlow{Intent: "login", ConfigHash: fingerprint}, 600); err != nil {
			t.Fatal(err)
		}
	}
	pending := token()
	if err = c.a.saveOAuthFlow(pending, "google", "pending", "", oauthFlow{Intent: "login", ConfigHash: oauthConfigHash(cfg), UserID: uid, Security: security, Subject: "subject"}, 300); err != nil {
		t.Fatal(err)
	}
	if err = c.a.saveOAuthFlow(grant, "google", "grant", "", oauthFlow{Intent: "login", ConfigHash: oauthConfigHash(cfg), UserID: uid, Security: security, Subject: "subject", AppID: app, KeyHash: hash(key), RedirectURI: redirect, Challenge: oauthChallenge(verifier)}, 600); err != nil {
		t.Fatal(err)
	}
	if err := exec.Command(ctl, "check-migration", legacy).Run(); err == nil {
		t.Fatal("Rust failed to honor Go directory lock")
	}
	if e := c.a.Close(); e != nil {
		t.Fatal(e)
	}
	for _, args := range [][]string{{"check-migration", legacy}, {"stage-copy", legacy, stage}} {
		if out, e := exec.Command(ctl, args...).CombinedOutput(); e != nil {
			t.Fatalf("%s: %s (%v)", args[0], out, e)
		}
	}
	if e := exec.Command(ctl, "stage-copy", legacy, stage).Run(); e == nil {
		t.Fatal("overwrote staging directory")
	}
	readKey := func(dir string) []byte {
		k, e := os.ReadFile(filepath.Join(dir, "master.key"))
		if e != nil {
			t.Fatal(e)
		}
		return k
	}
	if !bytes.Equal(readKey(legacy), readKey(stage)) {
		t.Fatal("master key changed")
	}
	for dir, want := range map[string]int{legacy: 3, stage: 4} {
		db, e := sql.Open("sqlite", filepath.Join(dir, "auth.db"))
		if e != nil {
			t.Fatal(e)
		}
		var v int
		e = db.QueryRow("PRAGMA user_version").Scan(&v)
		db.Close()
		if e != nil || v != want {
			t.Fatalf("wrong migration version %d", v)
		}
	}
	if a, e := New(Config{DataDir: stage}); e == nil {
		a.Close()
		t.Fatal("Go accepted Rust data")
	}
	ln, e := net.Listen("tcp4", "127.0.0.1:0")
	if e != nil {
		t.Fatal(e)
	}
	addr := ln.Addr().String()
	ln.Close()
	base := "http://" + addr
	proc := exec.Command(server)
	proc.Dir = t.TempDir()
	// Short socket path also fits Darwin's sockaddr_un limit.
	socketDir, err := os.MkdirTemp("", "agent-")
	if err != nil {
		t.Fatal(err)
	}
	defer os.RemoveAll(socketDir)
	socket := filepath.Join(socketDir, "agent.sock")
	listener, err := net.Listen("unix", socket)
	if err != nil {
		t.Fatal(err)
	}
	var jobCount atomic.Int32
	fakeAgent := &http.Server{Handler: http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.Header.Get("Cookie") != "" || r.Header.Get("Authorization") != "" {
			t.Error("forwarded browser credential")
		}
		switch r.URL.Path {
		case "/v2/status":
			json.NewEncoder(w).Encode(map[string]bool{"connected": true})
		case "/v2/jobs":
			var payload map[string]any
			if json.NewDecoder(r.Body).Decode(&payload) != nil || payload["actor"] != uid || payload["password"] != nil || payload["code"] != nil {
				t.Error("incorrect agent payload")
			}
			jobCount.Add(1)
			w.WriteHeader(202)
			json.NewEncoder(w).Encode(map[string]string{"status": "queued"})
		default:
			http.NotFound(w, r)
		}
	})}
	go fakeAgent.Serve(listener)
	defer fakeAgent.Close()
	proc.Env = append(os.Environ(), "AUTH_RUST_DEV_DATA_DIR="+stage, "AUTH_ADDR="+addr, "AUTH_PUBLIC_URL="+base, "AUTH_DEPLOY_SOCKET="+socket)
	if e := proc.Start(); e != nil {
		t.Fatal(e)
	}
	defer func() { _ = proc.Process.Signal(syscall.SIGTERM); _ = proc.Wait() }()
	client := http.Client{Timeout: 3 * time.Second}
	ready := false
	for i := 0; i < 100; i++ {
		if r, e := client.Get(base + "/healthz"); e == nil {
			r.Body.Close()
			if r.StatusCode == 204 {
				ready = true
				break
			}
		}
		time.Sleep(50 * time.Millisecond)
	}
	if !ready {
		t.Fatal("Rust server not ready")
	}
	req := func(path string, body any, cookie *http.Cookie, k, b string, want int) map[string]any {
		t.Helper()
		var data []byte
		method := "GET"
		if body != nil {
			data, _ = json.Marshal(body)
			method = "POST"
		}
		r, e := http.NewRequest(method, base+path, bytes.NewReader(data))
		if e != nil {
			t.Fatal(e)
		}
		r.Header.Set("Content-Type", "application/json")
		if cookie != nil {
			r.AddCookie(cookie)
		}
		if k != "" {
			r.Header.Set("X-API-Key", k)
		}
		if b != "" {
			r.Header.Set("Authorization", "Bearer "+b)
		}
		resp, e := client.Do(r)
		if e != nil {
			t.Fatal(e)
		}
		defer resp.Body.Close()
		if resp.StatusCode != want {
			t.Fatalf("%s: got %d want %d", path, resp.StatusCode, want)
		}
		var out map[string]any
		if e := json.NewDecoder(resp.Body).Decode(&out); e != nil {
			t.Fatal(e)
		}
		return out
	}
	if req("/api/me", nil, c.cookie, "", "", 200)["id"] != uid {
		t.Fatal("lost console session")
	}
	checkCallback := func(state, browserValue, want string) {
		t.Helper()
		noFollow := http.Client{Timeout: client.Timeout, CheckRedirect: func(*http.Request, []*http.Request) error { return http.ErrUseLastResponse }}
		r, err := http.NewRequest("GET", base+"/api/auth/oauth/google/callback?error=access_denied&state="+url.QueryEscape(state), nil)
		if err != nil {
			t.Fatal(err)
		}
		r.AddCookie(&http.Cookie{Name: "auth_oauth_" + hash(state)[:16], Value: browserValue})
		resp, err := noFollow.Do(r)
		if err != nil {
			t.Fatal(err)
		}
		defer resp.Body.Close()
		if resp.StatusCode != 303 || resp.Header.Get("Location") != base+"/?oauth_error="+want {
			t.Fatalf("OAuth callback: %d %q; want %s", resp.StatusCode, resp.Header.Get("Location"), want)
		}
	}
	checkCallback(callbackStates[0], token(), "invalid_state")
	checkCallback(callbackStates[0], browser, "cancelled")
	checkCallback(callbackStates[0], browser, "invalid_state")
	checkCallback(callbackStates[1], browser, "config_changed")
	checkCallback(callbackStates[1], browser, "invalid_state")
	pendingCookie := &http.Cookie{Name: "auth_oauth_pending", Value: pending}
	if req("/api/auth/oauth/pending", nil, pendingCookie, "", "", 200)["requires_2fa"] != true {
		t.Fatal("OAuth bypassed local 2FA")
	}
	for i := 0; i < 5; i++ {
		req("/api/auth/oauth/complete", map[string]string{"code": "invalid-code"}, pendingCookie, "", "", 401)
	}
	req("/api/auth/oauth/complete", map[string]string{"code": codes[2].(string)}, pendingCookie, "", "", 401)
	req("/api/admin/deployment", nil, nil, "", bearer, 401)
	if req("/api/admin/deployment", nil, c.cookie, "", "", 200)["connected"] != true {
		t.Fatal("Rust agent status unavailable")
	}
	deploy := map[string]string{"action": "recover", "idempotency_key": "contract-only", "password": "incorrect", "code": codes[3].(string)}
	req("/api/admin/deployment", deploy, c.cookie, "", "", 403)
	deploy["password"] = pw
	req("/api/admin/deployment", deploy, c.cookie, "", "", 202)
	req("/api/admin/deployment", deploy, c.cookie, "", "", 403)
	if jobCount.Load() != 1 {
		t.Fatal("deployment reauthentication failed")
	}
	public := req("/api/auth/oauth/providers", nil, nil, "", "", 200)["providers"].([]any)
	if len(public) != 1 || public[0].(map[string]any)["provider"] != "google" {
		t.Fatal("lost OAuth configuration")
	}
	provider := req("/api/admin/oauth", nil, c.cookie, "", "", 200)["providers"].([]any)[0].(map[string]any)
	if provider["client_id"] != cfg.ClientID || provider["has_secret"] != true || provider["client_secret"] != nil {
		t.Fatal("invalid OAuth configuration projection")
	}
	exchange := map[string]string{"code": grant, "code_verifier": token(), "redirect_uri": redirect}
	req("/v1/auth/oauth/exchange", exchange, nil, key, "", 401)
	exchange["code_verifier"] = verifier
	if req("/v1/auth/oauth/exchange", exchange, nil, key, "", 200)["access_token"] == nil {
		t.Fatal("lost legacy OAuth grant")
	}
	req("/v1/auth/oauth/exchange", exchange, nil, key, "", 401)
	if req("/api/admin/analytics", nil, c.cookie, "", "", 200)["timezone"] != "UTC" {
		t.Fatal("incorrect analytics")
	}
	if req("/api/admin/users/"+uid, nil, c.cookie, "", "", 200)["user"].(map[string]any)["id"] != uid {
		t.Fatal("incorrect admin user detail")
	}
	if req("/api/admin/directory?q=member", nil, c.cookie, "", "", 200)["total"] != float64(1) {
		t.Fatal("incorrect directory filter")
	}
	if req("/api/profile", nil, c.cookie, "", "", 200)["time_zone"] != "Asia/Shanghai" {
		t.Fatal("incorrect migrated profile")
	}
	if req("/v1/session", nil, nil, key, bearer, 200)["app_id"] != app {
		t.Fatal("lost application session")
	}
	req("/api/me", nil, &http.Cookie{Name: "auth_session", Value: bearer}, "", "", 401)
	req("/v1/session", nil, nil, "", bearer, 401)
	req("/api/auth/login", login(code), nil, "", "", 401)
	req("/api/auth/login", login(codes[0].(string)), nil, "", "", 401)
	if req("/api/auth/login", login(""), nil, "", "", 401)["requires_2fa"] != true {
		t.Fatal("lost 2FA")
	}
	req("/api/auth/login", login(codes[1].(string)), nil, "", "", 200)
	req("/api/auth/login", login(codes[1].(string)), nil, "", "", 401)
	req("/api/heartbeat", map[string]string{}, c.cookie, "", "", 200)
	req("/v1/session/heartbeat", map[string]string{}, nil, key, bearer, 200)
	req("/v1/auth/logout", map[string]string{}, nil, key, bearer, 200)
	req("/v1/session", nil, nil, key, bearer, 401)
	req("/api/auth/reset", map[string]string{"token": resetToken, "password": "new-password-123"}, nil, "", "", 200)
	req("/api/auth/reset", map[string]string{"token": resetToken, "password": "second-password-123"}, nil, "", "", 400)
	req("/api/me", nil, c.cookie, "", "", 401)
	req("/api/auth/login", login(codes[2].(string)), nil, "", "", 401)
	req("/api/auth/login", map[string]string{"email": email, "password": "new-password-123"}, nil, "", "", 401)
	req("/api/auth/login", map[string]string{"email": email, "password": "new-password-123", "code": codes[2].(string)}, nil, "", "", 200)
}
