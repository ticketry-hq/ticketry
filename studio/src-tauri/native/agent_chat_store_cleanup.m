#import <WebKit/WebKit.h>
#include <stdbool.h>

typedef void (*ticketry_chat_store_completion)(void *context, bool cleared);

// Called on the main thread with Ticketry's neutral child in the selected store.
void ticketry_chat_clear_data_store(void *native_view, void *context,
                                    ticketry_chat_store_completion completion) {
  WKWebView *view = (__bridge WKWebView *)native_view;
  if (![view isKindOfClass:WKWebView.class]) {
    completion(context, false);
    return;
  }
  [view.configuration.websiteDataStore removeDataOfTypes:[WKWebsiteDataStore allWebsiteDataTypes]
                                          modifiedSince:[NSDate distantPast]
                                      completionHandler:^{
                                        completion(context, true);
                                      }];
}
