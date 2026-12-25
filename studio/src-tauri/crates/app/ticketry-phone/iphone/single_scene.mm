// iOS 27 starts only apps that adopt scenes. tao does, once Info.plist says the
// app has several, but this app has one page: this file keeps it to one window.
#import <UIKit/UIKit.h>
#import <objc/runtime.h>

// tao's window. The system may take its scene away in the background.
static UIWindow *appWindow;

using Configure = void *(*)(id, SEL, UIApplication *, UISceneSession *, UISceneConnectionOptions *);
static Configure taoConfigure;

// tao 0.35 answers with an object it has already freed (tauri-apps/tao#1245, fixed
// in 0.36). Its call still registers its delegate class, so only the answer is made anew.
static UISceneConfiguration *configure(id self, SEL command, UIApplication *app,
                                       UISceneSession *session, UISceneConnectionOptions *options) {
  taoConfigure(self, command, app, session, options);
  UISceneConfiguration *configuration =
      [UISceneConfiguration configurationWithName:@"TaoScene" sessionRole:session.role];
  configuration.delegateClass = NSClassFromString(@"TaoSceneDelegate");
  return configuration;
}

static void replaceConfigure() {
  Class delegate = object_getClass(UIApplication.sharedApplication.delegate);
  Method method = class_getInstanceMethod(
      delegate, @selector(application:configurationForConnectingSceneSession:options:));
  if (method) taoConfigure = (Configure)method_setImplementation(method, (IMP)configure);
}

static void sceneConnected(UIScene *scene) {
  if (!appWindow || ![scene isKindOfClass:UIWindowScene.class]) return;
  UIScene *current = appWindow.windowScene;
  if (current == scene) return;
  if (current && [UIApplication.sharedApplication.connectedScenes containsObject:current]) {
    // A second window has no page of its own: return to the first.
    [UIApplication.sharedApplication requestSceneSessionActivation:current.session
                                                      userActivity:nil options:nil errorHandler:nil];
    [UIApplication.sharedApplication requestSceneSessionDestruction:scene.session
                                                            options:nil errorHandler:nil];
    return;
  }
  appWindow.windowScene = (UIWindowScene *)scene;
  [appWindow makeKeyAndVisible];
}

void keep_to_a_single_scene() {
  NSNotificationCenter *center = NSNotificationCenter.defaultCenter;
  [center addObserverForName:UIApplicationDidFinishLaunchingNotification object:nil queue:nil
                  usingBlock:^(NSNotification *) { replaceConfigure(); }];
  [center addObserverForName:UISceneWillConnectNotification object:nil queue:nil
                  usingBlock:^(NSNotification *note) { sceneConnected(note.object); }];
  [center addObserverForName:UISceneDidActivateNotification object:nil queue:nil
                  usingBlock:^(NSNotification *note) {
    if (!appWindow && [note.object isKindOfClass:UIWindowScene.class]) {
      appWindow = ((UIWindowScene *)note.object).windows.firstObject;
    }
  }];
}
