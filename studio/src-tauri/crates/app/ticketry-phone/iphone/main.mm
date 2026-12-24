// The app is the Rust library; `start_app` is its `mobile_entry_point`.
extern "C" void start_app();

int main() {
  start_app();
  return 0;
}
