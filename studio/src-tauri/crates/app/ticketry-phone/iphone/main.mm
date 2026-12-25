// The app is the Rust library; `start_app` is its `mobile_entry_point`.
extern "C" void start_app();
// single_scene.mm
void keep_to_a_single_scene();

int main() {
  @autoreleasepool { keep_to_a_single_scene(); }
  start_app();
  return 0;
}
