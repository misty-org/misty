#include <jni.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#include "include/misty_session.h"

static JavaVM *vm;
static jclass engine_class;
static jmethodID told_method;

JNIEXPORT jint JNICALL JNI_OnLoad(JavaVM *java, void *reserved) {
  JNIEnv *env;
  vm = java;
  if ((*java)->GetEnv(java, (void **)&env, JNI_VERSION_1_6) != JNI_OK) return JNI_ERR;
  jclass found = (*env)->FindClass(env, "com/mistysys/session/Engine");
  if (!found) return JNI_ERR;
  engine_class = (*env)->NewGlobalRef(env, found);
  told_method = (*env)->GetStaticMethodID(env, found, "told", "(J[B)V");
  return engine_class && told_method ? JNI_VERSION_1_6 : JNI_ERR;
}

// Text crosses as bytes, because Java's own C strings aren't UTF-8.
static char *text_of(JNIEnv *env, jbyteArray bytes) {
  jsize length = (*env)->GetArrayLength(env, bytes);
  char *text = malloc((size_t)length + 1);
  if (!text) return NULL;
  (*env)->GetByteArrayRegion(env, bytes, 0, length, (jbyte *)text);
  text[length] = 0;
  return text;
}

// Comes from a thread of the engine's own, which Java has to be told of first.
static void done(void *context, const char *answer) {
  JNIEnv *env;
  int added = 0;
  if ((*vm)->GetEnv(vm, (void **)&env, JNI_VERSION_1_6) != JNI_OK) {
    if ((*vm)->AttachCurrentThread(vm, &env, NULL) != JNI_OK) return;
    added = 1;
  }
  jsize size = (jsize)strlen(answer);
  jbyteArray bytes = (*env)->NewByteArray(env, size);
  if (bytes) {
    (*env)->SetByteArrayRegion(env, bytes, 0, size, (const jbyte *)answer);
    (*env)->CallStaticVoidMethod(env, engine_class, told_method, (jlong)(intptr_t)context, bytes);
    (*env)->DeleteLocalRef(env, bytes);
  }
  if ((*env)->ExceptionCheck(env)) (*env)->ExceptionClear(env);
  if (added) (*vm)->DetachCurrentThread(vm);
}

// Only in the engine for Android: see packages/session/src/android.rs.
void misty_session_trust(void *env, void *context);

JNIEXPORT void JNICALL Java_com_mistysys_session_Engine_trust(JNIEnv *env, jclass engine, jobject context) {
  misty_session_trust(env, context);
}

JNIEXPORT void JNICALL Java_com_mistysys_session_Engine_setUp(JNIEnv *env, jclass engine, jbyteArray about) {
  char *text = text_of(env, about);
  if (!text) return;
  misty_session_set_up(text);
  // It holds the key everything kept is sealed with.
  memset(text, 0, strlen(text));
  free(text);
}

JNIEXPORT void JNICALL Java_com_mistysys_session_Engine_start(JNIEnv *env, jclass engine, jbyteArray ask, jlong call) {
  char *text = text_of(env, ask);
  if (!text) return;
  misty_session_start(text, (void *)(intptr_t)call, done);
  free(text);
}

JNIEXPORT void JNICALL Java_com_mistysys_session_Engine_stop(JNIEnv *env, jclass engine, jbyteArray id) {
  char *text = text_of(env, id);
  if (!text) return;
  misty_session_stop(text);
  free(text);
}
