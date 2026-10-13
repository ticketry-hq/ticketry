import json, os, sys, time, subprocess

mode = sys.argv[1] if len(sys.argv) > 1 else 'ok'
def respond(request, result):
    print(json.dumps({'jsonrpc': '2.0', 'id': request['id'], 'result': result}), flush=True)

if mode in ('hang', 'tree-ok'):
    child = subprocess.Popen(['/bin/sleep', '60'])
    with open(sys.argv[2], 'w') as file:
        json.dump([os.getpid(), child.pid], file)
    if mode == 'hang':
        time.sleep(60)
if mode == 'offline':
    print('private-test-secret', file=sys.stderr)
    sys.exit(1)
if mode == 'invalid-response':
    print('private-test-secret', flush=True)
    time.sleep(60)
initialize = json.loads(sys.stdin.readline())
assert initialize['method'] == 'initialize'
respond(initialize, {'protocolVersion': 'unsupported' if mode == 'invalid-init' else '2024-11-05', 'capabilities': {'tools': {}}, 'serverInfo': {'name': 'ticketry', 'version': 'test'}})
initialized = json.loads(sys.stdin.readline())
assert initialized['method'] == 'notifications/initialized'
ping = json.loads(sys.stdin.readline())
assert ping['method'] == 'tools/call' and ping['params']['name'] == 'mcp_ping'
if mode == 'env':
    assert os.environ['TICKETRY_PROBE_TOKEN'] == 'private-test-value'
    assert sys.argv[2] == 'configured-argument'
if mode == 'ca':
    assert os.environ['SSL_CERT_FILE'] == os.path.abspath(sys.argv[2])
if mode == 'codex':
    assert os.environ['TICKETRY_PROBE_TOKEN'] == 'private-test-value'
    assert os.environ['TICKETRY_PROBE_FORWARDED'] == 'forwarded-test-value'
    assert os.getcwd() == os.path.realpath(sys.argv[2])
if mode == 'tool-hang':
    time.sleep(60)
if mode == 'oversized':
    print('x' * 65537, flush=True)
    time.sleep(60)
if mode == 'tool-error':
    respond(ping, {'isError': True, 'content': [{'type': 'text', 'text': 'private-test-secret'}]})
    time.sleep(60)
if mode == 'rpc-error':
    print(json.dumps({'jsonrpc': '2.0', 'id': ping['id'], 'error': {'code': -32603, 'message': 'private-test-secret'}}), flush=True)
    time.sleep(60)
respond(ping, {'content': [{'type': 'text', 'text': json.dumps({'status': 'ok', 'server': 'another-server' if mode == 'wrong-server' else 'ticketry'})}]})
sys.stdin.read()
